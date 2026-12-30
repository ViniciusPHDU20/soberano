mod appimage;
mod appimage_ui;
mod auto;

use gtk4::prelude::*;
use gtk4::{
    gdk, gio, glib, graphene::Point, Application, Box as GtkBox, Button, CheckButton, CssProvider,
    Entry, EventControllerKey, GestureClick, Label, Orientation, Stack, StackTransitionType, Window,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::RefCell;
use std::fs;
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

const APP_ID: &str = "org.soberano.sysup";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UpdateMode {
    Fast,
    Aur,
    Source,
}

impl UpdateMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Aur => "aur",
            Self::Source => "source",
        }
    }

    fn build_mode_str(self) -> &'static str {
        match self {
            Self::Fast => "binary",
            Self::Aur => "partial",
            Self::Source => "source",
        }
    }

    fn label_pt(self) -> &'static str {
        match self {
            Self::Fast => "Pré-compilado",
            Self::Aur => "Parcial / Híbrido",
            Self::Source => "Compilação Máxima",
        }
    }

    fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "aur" | "partial" => Self::Aur,
            "source" => Self::Source,
            _ => Self::Fast,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RebuildScope {
    Desktop,
    All,
}

impl RebuildScope {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::All => "all",
        }
    }

    fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("all") {
            Self::All
        } else {
            Self::Desktop
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutoSchedule {
    Manual,
    Periodic,
    Daily,
}

impl AutoSchedule {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Periodic => "periodic",
            Self::Daily => "daily",
        }
    }

    pub(crate) fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "manual" | "off" | "disabled" => Self::Manual,
            "daily" | "diario" => Self::Daily,
            _ => Self::Periodic,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SystemConf {
    install_profile: String,
    mode: UpdateMode,
    scope: RebuildScope,
    auto_mode: AutoSchedule,
    auto_time: String,
    notify_sys: bool,
    cpu_arch: String,
    host_arch: String,
    safe_jobs: String,
}

impl SystemConf {
    fn default_for_host() -> Self {
        Self {
            install_profile: "full".to_string(),
            mode: UpdateMode::Fast,
            scope: RebuildScope::Desktop,
            auto_mode: AutoSchedule::Periodic,
            auto_time: "04:00".to_string(),
            notify_sys: true,
            cpu_arch: std::env::consts::ARCH.to_string(),
            host_arch: std::env::consts::ARCH.to_string(),
            safe_jobs: num_cpus_fallback().to_string(),
        }
    }

    fn cpu_summary(&self) -> String {
        let jobs_part = if self.safe_jobs.is_empty() {
            String::new()
        } else {
            format!(" • -j{}", self.safe_jobs)
        };
        let prof_part = if self.install_profile.is_empty() {
            String::new()
        } else {
            format!(" • Perfil {}", self.install_profile.to_uppercase())
        };
        format!("{}{jobs_part}{prof_part}", self.cpu_arch)
    }
}

struct PendingStats {
    repo_count: usize,
    aur_count: usize,
    dot_count: usize,
    soberano_ver: String,
    legacy_pkgs: Vec<String>,
    orphan_pkgs: Vec<String>,
    auto_status: auto::AutoStatus,
}

fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string())
}

fn config_dir() -> PathBuf {
    let home = home_dir();
    std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(home).join(".config"))
}

fn system_conf_path() -> PathBuf {
    config_dir().join("soberano/system.conf")
}

fn timer_override_path() -> PathBuf {
    config_dir().join("systemd/user/soberano-autoupdate.timer.d/schedule.conf")
}

fn socket_path() -> PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(dir).join("soberano_sysup.sock")
}

fn num_cpus_fallback() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}

/// Validates a 24-hour `HH:MM` schedule string and returns canonical zero-padded `HH:MM`.
pub(crate) fn parse_hhmm(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let Some((h_s, m_s)) = trimmed.split_once(':') else {
        return Err("Use o formato 24h HH:MM (ex.: 04:00 ou 20:30).".to_string());
    };
    if h_s.is_empty() || h_s.len() > 2 || m_s.len() != 2 {
        return Err("Horário inválido (use HH:MM, ex.: 04:00).".to_string());
    }
    let h: u32 = h_s
        .parse()
        .map_err(|_| "Hora inválida (use 00..23).".to_string())?;
    let m: u32 = m_s
        .parse()
        .map_err(|_| "Minuto inválido (use 00..59).".to_string())?;
    if h > 23 || m > 59 {
        return Err("Horário fora do intervalo 00:00–23:59.".to_string());
    }
    Ok(format!("{h:02}:{m:02}"))
}

/// Parses `~/.config/soberano/system.conf` cleanly, keeping compatibility with older configs
/// that only had `BUILD_MODE` or `SYSUP_DEFAULT_MODE`.
pub(crate) fn parse_system_conf_str(raw: &str, fallback_auto: AutoSchedule) -> SystemConf {
    let mut cfg = SystemConf::default_for_host();
    cfg.auto_mode = fallback_auto;
    let mut saw_default_mode = false;
    let mut build_mode_raw = String::new();

    for line in raw.lines() {
        let clean = line.trim();
        if clean.starts_with('#') || clean.is_empty() {
            continue;
        }
        if let Some((k, v)) = clean.split_once('=') {
            let val = v.trim().trim_matches('"').trim_matches('\'');
            match k.trim() {
                "INSTALL_PROFILE" if !val.is_empty() => cfg.install_profile = val.to_string(),
                "BUILD_MODE" => build_mode_raw = val.to_string(),
                "SYSUP_DEFAULT_MODE" => {
                    saw_default_mode = true;
                    cfg.mode = match val {
                        "aur" | "partial" => UpdateMode::Aur,
                        "source" => UpdateMode::Source,
                        _ => UpdateMode::Fast,
                    };
                }
                "SYSUP_REBUILD_SCOPE" => {
                    cfg.scope = if val == "all" {
                        RebuildScope::All
                    } else {
                        RebuildScope::Desktop
                    };
                }
                "AUTO_UPDATE_MODE" if !val.is_empty() => {
                    cfg.auto_mode = AutoSchedule::parse(val);
                }
                "AUTO_UPDATE_TIME" => {
                    if let Ok(norm) = parse_hhmm(val) {
                        cfg.auto_time = norm;
                    }
                }
                "AUTO_UPDATE_NOTIFY_SYS" => {
                    cfg.notify_sys = !matches!(val, "false" | "0" | "no");
                }
                "CPU_ARCH" if !val.is_empty() => cfg.cpu_arch = val.to_string(),
                "HOST_ARCH" if !val.is_empty() => cfg.host_arch = val.to_string(),
                "SAFE_JOBS" if !val.is_empty() => cfg.safe_jobs = val.to_string(),
                _ => {}
            }
        }
    }

    if !saw_default_mode && !build_mode_raw.is_empty() {
        cfg.mode = match build_mode_raw.as_str() {
            "source" => UpdateMode::Source,
            "partial" | "aur" => UpdateMode::Aur,
            _ => UpdateMode::Fast,
        };
    }
    cfg
}

fn render_system_conf(cfg: &SystemConf) -> String {
    format!(
        "# Soberano System Profile & Build Configuration\n\
         INSTALL_PROFILE=\"{}\"\n\
         BUILD_MODE=\"{}\"\n\
         SYSUP_DEFAULT_MODE=\"{}\"\n\
         SYSUP_REBUILD_SCOPE=\"{}\"\n\
         AUTO_UPDATE_MODE=\"{}\"\n\
         AUTO_UPDATE_TIME=\"{}\"\n\
         AUTO_UPDATE_NOTIFY_SYS=\"{}\"\n\
         CPU_ARCH=\"{}\"\n\
         HOST_ARCH=\"{}\"\n\
         SAFE_JOBS=\"{}\"\n",
        cfg.install_profile,
        cfg.mode.build_mode_str(),
        cfg.mode.as_str(),
        cfg.scope.as_str(),
        cfg.auto_mode.as_str(),
        cfg.auto_time,
        if cfg.notify_sys { "true" } else { "false" },
        cfg.cpu_arch,
        cfg.host_arch,
        cfg.safe_jobs,
    )
}

/// Builds the systemd drop-in override for `soberano-autoupdate.timer` when Daily mode is active.
/// Clears `OnBootSec`/`OnUnitActiveSec` first so only the chosen wall-clock `OnCalendar` fires.
fn build_timer_override_conf(hhmm: &str) -> Result<String, String> {
    let norm = parse_hhmm(hhmm)?;
    Ok(format!(
        "# Gerenciado pelo Soberano Update (soberano-sysup-rs)\n\
         [Timer]\n\
         OnBootSec=\n\
         OnUnitActiveSec=\n\
         OnCalendar=*-*-* {norm}:00\n\
         RandomizedDelaySec=2min\n\
         Persistent=true\n"
    ))
}

fn detect_live_timer_schedule() -> AutoSchedule {
    let enabled = Command::new("systemctl")
        .args(["--user", "is-enabled", "--quiet", "soberano-autoupdate.timer"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !enabled {
        return AutoSchedule::Manual;
    }
    if timer_override_path().is_file() {
        AutoSchedule::Daily
    } else {
        AutoSchedule::Periodic
    }
}

fn load_system_conf() -> SystemConf {
    let fallback_auto = detect_live_timer_schedule();
    match fs::read_to_string(system_conf_path()) {
        Ok(raw) => parse_system_conf_str(&raw, fallback_auto),
        Err(_) => {
            let mut def = SystemConf::default_for_host();
            def.auto_mode = fallback_auto;
            def
        }
    }
}

fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("criar diretório {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&tmp, content).map_err(|e| format!("gravar {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("renomear {}: {e}", path.display())
    })
}

fn apply_preferences(cfg: &SystemConf) -> Result<String, String> {
    let norm_time = parse_hhmm(&cfg.auto_time)?;
    let mut normalized = cfg.clone();
    normalized.auto_time = norm_time.clone();

    atomic_write(&system_conf_path(), &render_system_conf(&normalized))?;

    let override_path = timer_override_path();
    let base_msg = match normalized.auto_mode {
        AutoSchedule::Daily => {
            let dropin = build_timer_override_conf(&norm_time)?;
            atomic_write(&override_path, &dropin)?;
            let _ = Command::new("systemctl").args(["--user", "daemon-reload"]).status();
            let _ = Command::new("systemctl")
                .args(["--user", "enable", "--now", "soberano-autoupdate.timer"])
                .status();
            format!(
                "✓ Salvo: Diário às {norm_time} • Perfil {}",
                normalized.mode.label_pt()
            )
        }
        AutoSchedule::Periodic => {
            if override_path.exists() {
                let _ = fs::remove_file(&override_path);
            }
            let _ = Command::new("systemctl").args(["--user", "daemon-reload"]).status();
            let _ = Command::new("systemctl")
                .args(["--user", "enable", "--now", "soberano-autoupdate.timer"])
                .status();
            format!(
                "✓ Salvo: Automático (2h) • Perfil {}",
                normalized.mode.label_pt()
            )
        }
        AutoSchedule::Manual => {
            let _ = Command::new("systemctl")
                .args(["--user", "disable", "--now", "soberano-autoupdate.timer"])
                .status();
            format!(
                "✓ Salvo: Somente Manual • Perfil {}",
                normalized.mode.label_pt()
            )
        }
    };

    let auto_st = auto::probe_auto_status();
    if auto_st.is_fully_active() {
        auto::sync_system_timer_non_interactive()?;
        let hint = if normalized.auto_mode == AutoSchedule::Periodic
            && normalized.mode == UpdateMode::Source
        {
            " (dica: Diário economiza CPU/SSD no modo Source)"
        } else {
            ""
        };
        return Ok(format!("{base_msg} • Autônomo sincronizado{hint}"));
    }
    Ok(base_msg)
}

fn build_css() -> String {
    let colors = soberano_theme_style::load_matugen_gtk_css();
    let (st, texture) = soberano_theme_style::ThemeUiStyle::resolve_for_app(
        "sysup",
        ".sysup-shell",
        ".sysup-stats, .sysup-card, button.mode-btn",
    );
    let shell_bg = st.shell_bg_css("@window_bg_color");
    let shell_border = st.shell_border_css("@accent_color", "@window_fg_color");
    let entry_sb = st.entry_and_scrollbar_css("@accent_color", "@window_fg_color");
    format!(
        "{colors}
        window {{
            background-color: transparent;
        }}
        .sysup-backdrop {{
            background-color: rgba(6, 8, 12, 0.44);
        }}
        .sysup-shell {{
            background-image: none;
            background-color: {shell_bg};
            border: {shell_bw}px solid {shell_border};
            border-radius: {shell_radius}px;
            padding: 18px 20px;
            box-shadow: 0 22px 52px rgba(0, 0, 0, 0.58);
            font-family: {font_family};
        }}
        .sysup-shell.sysup-terminal {{
            border-radius: 0px;
            font-family: 'JetBrainsMono Nerd Font', monospace;
        }}
        .sysup-shell.sysup-terminal .mode-card,
        .sysup-shell.sysup-terminal .sysup-stat-box,
        .sysup-shell.sysup-terminal .sched-card {{
            border-radius: 0px;
        }}
        .sysup-title {{
            font-size: 16px;
            font-weight: 800;
            color: @accent_color;
            text-transform: {title_transform};
            letter-spacing: {letter_spacing};
        }}
        .sysup-sub {{
            font-size: 11.5px;
            color: alpha(@window_fg_color, 0.70);
        }}
        .sysup-section-lbl {{
            font-size: 11px;
            font-weight: 800;
            color: alpha(@window_fg_color, 0.82);
            text-transform: {title_transform};
            letter-spacing: {letter_spacing};
        }}
        .sysup-stats, .sysup-card {{
            background-image: none;
            background-color: alpha(@card_bg_color, 0.58);
            border: 1px solid alpha(@window_fg_color, 0.12);
            border-radius: {card_radius}px;
            padding: 10px 12px;
        }}
        .sysup-legacy {{
            background-color: alpha(@accent_color, 0.12);
            border: 1px solid alpha(@accent_color, 0.48);
            border-radius: {card_radius}px;
            padding: 8px 12px;
        }}
        .sysup-stat-val {{
            font-size: 14px;
            font-weight: 800;
            color: @accent_color;
        }}
        .sysup-stat-lbl {{
            font-size: 10.5px;
            color: alpha(@window_fg_color, 0.65);
        }}
        button.mode-btn, .mode-btn {{
            background-image: none;
            background-color: alpha(@card_bg_color, 0.52);
            border: 1px solid alpha(@window_fg_color, 0.12);
            border-radius: {card_radius}px;
            padding: 9px 12px;
            box-shadow: none;
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}
        button.mode-btn:hover, .mode-btn:hover {{
            border-color: alpha(@accent_color, 0.65);
        }}
        button.mode-btn.selected, .mode-btn.selected {{
            background-image: none;
            background-color: alpha(@accent_color, 0.16);
            border: 1px solid @accent_color;
        }}
        .mode-title {{
            font-size: 13px;
            font-weight: 800;
            color: @window_fg_color;
        }}
        .mode-time {{
            font-size: 11px;
            font-weight: 700;
            color: @accent_color;
        }}
        .mode-desc {{
            font-size: 11px;
            color: alpha(@window_fg_color, 0.72);
        }}
        button.scope-btn, .scope-btn {{
            background-image: none;
            background-color: alpha(@card_bg_color, 0.68);
            border: 1px solid alpha(@window_fg_color, 0.14);
            border-radius: {pill_radius}px;
            padding: 5px 11px;
            font-size: 11.5px;
            font-weight: 700;
            color: alpha(@window_fg_color, 0.80);
            box-shadow: none;
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}
        button.scope-btn:hover {{
            border-color: alpha(@accent_color, 0.65);
        }}
        button.scope-btn.selected, .scope-btn.selected {{
            background-image: none;
            background-color: @accent_color;
            color: @accent_fg_color;
            border-color: @accent_color;
        }}
        entry.time-entry {{
            background-color: alpha(@window_bg_color, 0.72);
            border: 1px solid alpha(@accent_color, 0.45);
            border-radius: {control_radius}px;
            padding: 4px 8px;
            color: @window_fg_color;
            font-weight: 700;
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}
        .sysup-status-ok {{
            font-size: 11px;
            font-weight: 700;
            color: @accent_color;
        }}
        .sysup-status-err {{
            font-size: 11px;
            font-weight: 700;
            color: @destructive_color;
        }}
        .sysup-auto-sep {{
            background-color: alpha(@window_fg_color, 0.12);
            min-height: 1px;
            margin-top: 2px;
            margin-bottom: 2px;
        }}
        .sysup-badge-on {{
            background-color: alpha(@accent_color, 0.22);
            border: 1px solid @accent_color;
            border-radius: {pill_radius}px;
            padding: 2px 8px;
            font-size: 10px;
            font-weight: 800;
            color: @accent_color;
        }}
        .sysup-badge-off {{
            background-color: alpha(@card_bg_color, 0.65);
            border: 1px solid alpha(@window_fg_color, 0.22);
            border-radius: {pill_radius}px;
            padding: 2px 8px;
            font-size: 10px;
            font-weight: 800;
            color: alpha(@window_fg_color, 0.72);
        }}
        button.scope-btn.danger-btn {{
            border-color: alpha(@destructive_color, 0.55);
            color: @destructive_color;
        }}
        button.scope-btn.danger-btn:hover {{
            background-color: alpha(@destructive_color, 0.16);
            border-color: @destructive_color;
        }}
        button.action-cancel, .action-cancel {{
            background-image: none;
            background-color: alpha(@card_bg_color, 0.72);
            border: 1px solid alpha(@window_fg_color, 0.14);
            border-radius: {control_radius}px;
            padding: 8px 13px;
            font-weight: 700;
            color: @window_fg_color;
            box-shadow: none;
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}
        button.action-secondary, .action-secondary {{
            background-image: none;
            background-color: alpha(@accent_color, 0.18);
            border: 1px solid alpha(@accent_color, 0.55);
            border-radius: {control_radius}px;
            padding: 8px 14px;
            font-weight: 800;
            color: @window_fg_color;
            box-shadow: none;
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}
        button.action-secondary:hover {{
            background-color: alpha(@accent_color, 0.30);
        }}
        button.action-start, .action-start {{
            background-image: none;
            background-color: @accent_color;
            border: 1px solid @accent_color;
            border-radius: {control_radius}px;
            padding: 8px 16px;
            font-weight: 800;
            color: @accent_fg_color;
            box-shadow: none;
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}
        .sysup-tabs {{
            background-color: alpha(@card_bg_color, 0.55);
            border: 1px solid alpha(@window_fg_color, 0.12);
            border-radius: {pill_radius}px;
            padding: 3px;
        }}
        button.sysup-tab-btn {{
            background-image: none;
            background-color: transparent;
            border: 1px solid transparent;
            border-radius: {pill_radius}px;
            padding: 5px 12px;
            font-size: 11.5px;
            font-weight: 800;
            color: alpha(@window_fg_color, 0.72);
            box-shadow: none;
            outline-style: none;
            outline-width: 0px;
            outline-color: transparent;
        }}
        button.sysup-tab-btn:hover {{
            color: @window_fg_color;
            border-color: alpha(@accent_color, 0.40);
        }}
        button.sysup-tab-btn.selected {{
            background-color: @accent_color;
            color: @accent_fg_color;
            border-color: @accent_color;
        }}
        .appimage-card {{
            padding: 9px 11px;
        }}
        .appimage-meta {{
            font-size: 10.5px;
            color: alpha(@window_fg_color, 0.65);
        }}
        .appimage-drawer {{
            border-top: 1px solid alpha(@window_fg_color, 0.12);
            margin-top: 4px;
            padding-top: 8px;
        }}
        .appimage-icon {{
            border-radius: {control_radius}px;
        }}
        .appimage-scroll {{
            background-color: transparent;
        }}
        {texture}
        {entry_sb}
        ",
        shell_bw = st.shell_bw,
        shell_radius = st.shell_radius,
        font_family = st.font_family,
        title_transform = st.title_transform,
        letter_spacing = st.letter_spacing,
        card_radius = st.card_radius,
        control_radius = st.control_radius,
        pill_radius = st.pill_radius,
    )
}

fn sync_gtk_color_scheme() {
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(
            !soberano_theme_style::is_light_theme_active(),
        );
    }
}

fn install_fresh_provider(slot: &Rc<RefCell<Option<CssProvider>>>, window: Option<&Window>) {
    sync_gtk_color_scheme();
    let next = CssProvider::new();
    next.load_from_string(&build_css());
    if let Some(display) = gdk::Display::default() {
        if let Some(prev) = slot.borrow_mut().take() {
            gtk4::style_context_remove_provider_for_display(&display, &prev);
        }
        gtk4::style_context_add_provider_for_display(
            &display,
            &next,
            gtk4::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
        *slot.borrow_mut() = Some(next);
    }
    if let Some(win) = window {
        win.queue_draw();
    }
}

/// Zero-polling directory inotify watcher: reloads theme CSS cleanly with trailing-edge debounce.
fn watch_theme_changes(
    provider_slot: Rc<RefCell<Option<CssProvider>>>,
    window: Window,
) -> Vec<gio::FileMonitor> {
    let home = home_dir();
    let cache_dir = PathBuf::from(
        std::env::var("XDG_CACHE_HOME").unwrap_or_else(|_| format!("{home}/.cache")),
    );
    let gtk4_dir = config_dir().join("gtk-4.0");
    let colors_path = gtk4_dir.join("colors.css");

    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let schedule_reload = {
        let pending = Rc::clone(&pending);
        let slot = Rc::clone(&provider_slot);
        let win = window.clone();
        let colors_path = colors_path.clone();
        Rc::new(move || {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let pending_inner = Rc::clone(&pending);
            let slot_inner = Rc::clone(&slot);
            let win_inner = win.clone();
            let colors_inner = colors_path.clone();
            let id = glib::timeout_add_local_once(Duration::from_millis(150), move || {
                *pending_inner.borrow_mut() = None;
                let empty_colors = fs::metadata(&colors_inner)
                    .map(|m| m.len() == 0)
                    .unwrap_or(false);
                if empty_colors {
                    let slot_retry = Rc::clone(&slot_inner);
                    let win_retry = win_inner.clone();
                    glib::timeout_add_local_once(Duration::from_millis(200), move || {
                        install_fresh_provider(&slot_retry, Some(&win_retry));
                    });
                    return;
                }
                install_fresh_provider(&slot_inner, Some(&win_inner));
            });
            *pending.borrow_mut() = Some(id);
        })
    };

    let mut monitors = Vec::new();
    let watched_dirs: [(PathBuf, &[&str]); 2] = [
        (gtk4_dir, &["colors.css", "settings.ini"]),
        (
            cache_dir,
            &[
                soberano_theme_style::ACTIVE_THEME_FILE,
                soberano_theme_style::ACTIVE_EXT_SLUG_FILE,
                soberano_theme_style::ACTIVE_UI_OVERRIDE_FILE,
                soberano_theme_style::MATUGEN_LIGHT_FILE,
                soberano_theme_style::APP_THEMES_FILE,
            ],
        ),
    ];
    for (dir, names) in watched_dirs {
        let dir_file = gio::File::for_path(&dir);
        if let Ok(mon) =
            dir_file.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        {
            let trigger = Rc::clone(&schedule_reload);
            let allow: Vec<String> = names.iter().map(|s| (*s).to_string()).collect();
            mon.connect_changed(move |_, file, other, _| {
                let matches = |f: &gio::File| {
                    f.basename()
                        .and_then(|b| b.to_str().map(|s| allow.iter().any(|a| a == s)))
                        .unwrap_or(false)
                };
                if matches(file) || other.is_some_and(matches) {
                    trigger();
                }
            });
            monitors.push(mon);
        }
    }
    monitors
}

fn fetch_pending_counts() -> PendingStats {
    let repo_count = Command::new("checkupdates")
        .output()
        .or_else(|_| Command::new("pacman").arg("-Qu").output())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0);

    let aur_count = Command::new("yay")
        .arg("-Qua")
        .output()
        .or_else(|_| Command::new("paru").arg("-Qua").output())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0);

    let home = home_dir();
    let dot_dir = format!("{home}/dotfiles");
    let dot_count = Command::new("git")
        .args(["-C", &dot_dir, "rev-list", "--count", "HEAD..@{u}"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .parse::<usize>()
                .unwrap_or(0)
        })
        .unwrap_or(0);

    let soberano_ver = Command::new("git")
        .args(["-C", &dot_dir, "describe", "--tags", "--always"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "local".to_string());

    let cleanup_script = format!("{dot_dir}/scripts/soberano-cleanup-legacy.sh");
    let legacy_pkgs = if Path::new(&cleanup_script).is_file() {
        Command::new("bash")
            .args([&cleanup_script, "--list"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let orphan_pkgs = auto::find_strict_orphans();
    let auto_status = auto::probe_auto_status();

    PendingStats {
        repo_count,
        aur_count,
        dot_count,
        soberano_ver,
        legacy_pkgs,
        orphan_pkgs,
        auto_status,
    }
}

fn spawn_kitty_command(title: &str, cmd: &str) {
    let full = format!("{cmd}; echo ''; read -n1 -r -p 'Pressione qualquer tecla para fechar...'");
    let _ = Command::new("kitty")
        .args(["--class", "float_monitor", "--title", title, "-e", "bash", "-lc", &full])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn launch_update_terminal(mode: UpdateMode, scope: RebuildScope, project_only: bool, save_default: bool) {
    let home = home_dir();
    let save_flag = if save_default { "--save-default" } else { "" };
    let proj_flag = if project_only { "--project-only" } else { "" };
    let title = if project_only {
        "Soberano — Upgrade do Projeto"
    } else {
        "Soberano Update — Sistema & Projeto"
    };
    let cmd = format!(
        "\"{home}/dotfiles/scripts/soberano-sysup-run.sh\" --mode {} --scope {} {} {}",
        mode.as_str(),
        scope.as_str(),
        proj_flag,
        save_flag
    );
    spawn_kitty_command(title, &cmd);
}

fn launch_legacy_cleanup_terminal() {
    let home = home_dir();
    let cmd = format!("\"{home}/dotfiles/scripts/soberano-cleanup-legacy.sh\"");
    spawn_kitty_command("Soberano — Limpeza de Legados", &cmd);
}

fn launch_orphan_cleanup_terminal() {
    let home = home_dir();
    let cmd = format!("\"{home}/dotfiles/scripts/soberano-cleanup-orphans.sh\"");
    spawn_kitty_command("Soberano — Limpeza de Órfãos", &cmd);
}

fn launch_enable_auto_terminal(cfg: &SystemConf) {
    let home = home_dir();
    let user = std::env::var("USER").unwrap_or_else(|_| "root".to_string());
    let norm_time = parse_hhmm(&cfg.auto_time).unwrap_or_else(|_| "04:00".to_string());
    let sched = if cfg.auto_mode == AutoSchedule::Manual {
        AutoSchedule::Daily
    } else {
        cfg.auto_mode
    };
    let cmd = format!(
        "printf '\\033[1;36m:: Ativando Modo Autônomo Soberano (1 única senha)\\033[0m\\n\
         • Instala helper root endurecido (/usr/local/libexec/soberano-sysup-helper)\\n\
         • Regra sudoers sem wildcards validada com visudo (/etc/sudoers.d/50-soberano-sysup)\\n\
         • Timer systemd atualiza sistema oficial + Soberano e limpa legados e órfãos estritos\\n\
         • Adia automaticamente durante jogos, tela cheia ou bateria; nunca reinicia sozinho\\n\
         • Você pode revogar tudo com 1 clique no painel a qualquer momento.\\n\\n'; \
         sudo \"{home}/dotfiles/scripts/soberano-sysup-rs\" --install-auto-helper \
         --user \"{user}\" --mode {} --scope {} --schedule {} --time {}",
        cfg.mode.as_str(),
        cfg.scope.as_str(),
        sched.as_str(),
        norm_time
    );
    spawn_kitty_command("Soberano — Ativar Modo Autônomo", &cmd);
}

fn launch_disable_auto_terminal() {
    let home = home_dir();
    let cmd = format!(
        "printf '\\033[1;33m:: Revogando Modo Autônomo Soberano\\033[0m\\n\
         Remove o helper root, a regra sudoers e o timer autônomo de sistema.\\n\\n'; \
         sudo \"{home}/dotfiles/scripts/soberano-sysup-rs\" --uninstall-auto-helper"
    );
    spawn_kitty_command("Soberano — Revogar Modo Autônomo", &cmd);
}

fn launch_auto_log_terminal() {
    let cmd = format!(
        "printf '\\033[1;36m:: Log do Modo Autônomo ({})\\033[0m\\n\\n'; \
         if [ -f \"{}\" ]; then tail -n 80 \"{}\"; else echo 'Nenhum registro ainda.'; fi",
        auto::LOG_PATH,
        auto::LOG_PATH,
        auto::LOG_PATH
    );
    spawn_kitty_command("Soberano — Log do Modo Autônomo", &cmd);
}

fn run_cli() -> glib::ExitCode {
    let conf = load_system_conf();
    let stats = fetch_pending_counts();
    println!("=== Soberano Central de Atualização & Compilação ({}) ===", stats.soberano_ver);
    println!("Hardware: {}", conf.cpu_summary());
    println!(
        "Agendamento: {} ({}) | Notificar Arch/AUR: {}",
        conf.auto_mode.as_str(),
        conf.auto_time,
        if conf.notify_sys { "sim" } else { "não" }
    );
    println!(
        "Pendentes: {} oficiais | {} AUR | {} commits Soberano\n",
        stats.repo_count, stats.aur_count, stats.dot_count
    );
    if !stats.legacy_pkgs.is_empty() {
        println!(
            "Legados removíveis com segurança: {} (rode soberano-cleanup-legacy)\n",
            stats.legacy_pkgs.join(", ")
        );
    }
    if !stats.orphan_pkgs.is_empty() {
        println!(
            "Órfãos estritos (pacman -Qdtq): {} (rode soberano-cleanup-orphans)\n",
            stats.orphan_pkgs.join(", ")
        );
    }
    println!("Escolha a ação:");
    println!("  [1] Pré-compilado (pacman -Syu binário + AUR + Projeto Soberano)");
    println!("  [2] Parcial / Híbrido (AUR + suíte Rust compilada para sua CPU)");
    println!("  [3] Compilação Máxima (Source ABS/PKGBUILD + AUR + Rust -march=native)");
    println!("  [4] Somente Projeto Soberano (sem pacman/sudo)");
    print!("Opção [padrão {}]: ", conf.mode.as_str());
    let _ = std::io::stdout().flush();

    let mut input = String::new();
    let _ = std::io::stdin().read_line(&mut input);
    let (mode, project_only) = match input.trim() {
        "1" | "fast" | "binary" => (UpdateMode::Fast, false),
        "2" | "aur" | "partial" => (UpdateMode::Aur, false),
        "3" | "source" => (UpdateMode::Source, false),
        "4" | "project" => (conf.mode, true),
        _ => (conf.mode, false),
    };

    let home = home_dir();
    let script = format!("{home}/dotfiles/scripts/soberano-sysup-run.sh");
    let mut args = vec!["--mode", mode.as_str(), "--scope", conf.scope.as_str()];
    if project_only {
        args.push("--project-only");
    }
    let status = Command::new(&script).args(&args).status();
    match status {
        Ok(s) if s.success() => glib::ExitCode::SUCCESS,
        _ => glib::ExitCode::FAILURE,
    }
}

fn build_ui(app: &Application, sock_path: PathBuf, start_on_appimages: bool) {
    let init_conf = load_system_conf();

    let provider_slot: Rc<RefCell<Option<CssProvider>>> = Rc::new(RefCell::new(None));
    install_fresh_provider(&provider_slot, None);

    let window = Window::builder()
        .application(app)
        .title("Soberano Update — Central de Atualização & Compilação")
        .build();
    let theme_monitors = Rc::new(watch_theme_changes(Rc::clone(&provider_slot), window.clone()));
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::OnDemand);
    window.set_exclusive_zone(-1);
    window.set_namespace(Some("soberano-sysup"));
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        window.set_anchor(edge, true);
    }

    let close_window = {
        let app_clone = app.clone();
        let sock_clone = sock_path.clone();
        let _keep_monitors = Rc::clone(&theme_monitors);
        Rc::new(move || {
            let _ = &_keep_monitors;
            let _ = fs::remove_file(&sock_clone);
            app_clone.quit();
        })
    };

    let backdrop = GtkBox::new(Orientation::Vertical, 0);
    backdrop.add_css_class("sysup-backdrop");
    backdrop.set_hexpand(true);
    backdrop.set_vexpand(true);

    let sysup_layout = soberano_theme_style::read_tool_layout("sysup");

    let shell_gap = if matches!(sysup_layout.as_str(), "compact" | "minimal") {
        7
    } else {
        10
    };
    let shell = GtkBox::new(Orientation::Vertical, shell_gap);
    shell.add_css_class("sysup-shell");
    match sysup_layout.as_str() {
        "wide" | "split-flipped" => {
            shell.set_size_request(980, -1);
            shell.set_halign(gtk4::Align::Center);
            shell.set_valign(gtk4::Align::Center);
            shell.set_hexpand(true);
            shell.set_vexpand(true);
        }
        "banner-top" => {
            shell.set_size_request(1140, -1);
            shell.set_halign(gtk4::Align::Center);
            shell.set_valign(gtk4::Align::Start);
            shell.set_hexpand(true);
            shell.set_vexpand(true);
            shell.set_margin_top(28);
        }
        "cards-row" => {
            shell.set_size_request(1060, -1);
            shell.set_halign(gtk4::Align::Center);
            shell.set_valign(gtk4::Align::Center);
            shell.set_hexpand(true);
            shell.set_vexpand(true);
        }
        "dock" => {
            shell.set_size_request(490, -1);
            shell.set_halign(gtk4::Align::End);
            shell.set_valign(gtk4::Align::Fill);
            shell.set_hexpand(true);
            shell.set_vexpand(true);
            shell.set_margin_top(16);
            shell.set_margin_bottom(16);
            shell.set_margin_end(16);
        }
        "dock-left" => {
            shell.set_size_request(490, -1);
            shell.set_halign(gtk4::Align::Start);
            shell.set_valign(gtk4::Align::Fill);
            shell.set_hexpand(true);
            shell.set_vexpand(true);
            shell.set_margin_top(16);
            shell.set_margin_bottom(16);
            shell.set_margin_start(16);
        }
        "terminal" => {
            shell.add_css_class("sysup-terminal");
            shell.set_size_request(760, -1);
            shell.set_halign(gtk4::Align::Center);
            shell.set_valign(gtk4::Align::Center);
            shell.set_hexpand(true);
            shell.set_vexpand(true);
        }
        "compact" | "minimal" => {
            shell.set_size_request(if sysup_layout == "minimal" { 460 } else { 480 }, -1);
            shell.set_halign(gtk4::Align::Center);
            shell.set_valign(gtk4::Align::Center);
            shell.set_hexpand(true);
            shell.set_vexpand(true);
        }
        _ => {
            shell.set_size_request(580, -1);
            shell.set_halign(gtk4::Align::Center);
            shell.set_valign(gtk4::Align::Center);
            shell.set_hexpand(true);
            shell.set_vexpand(true);
        }
    }

    let sys_page = GtkBox::new(Orientation::Vertical, shell_gap);
    sys_page.set_hexpand(true);

    let wide_split = GtkBox::new(Orientation::Horizontal, 16);
    let left_col = GtkBox::new(Orientation::Vertical, 10);
    left_col.set_hexpand(true);
    let right_col = GtkBox::new(Orientation::Vertical, 8);
    right_col.set_hexpand(true);
    let modes_row = GtkBox::new(Orientation::Horizontal, 10);
    modes_row.set_homogeneous(true);
    let is_wide = matches!(sysup_layout.as_str(), "wide" | "split-flipped");
    let is_cards_row = matches!(sysup_layout.as_str(), "banner-top" | "cards-row");
    let main_target: &GtkBox = if is_wide { &left_col } else { &sys_page };
    let modes_target: &GtkBox = if is_wide {
        &right_col
    } else if is_cards_row {
        &modes_row
    } else {
        &sys_page
    };

    // Header
    let hdr_box = GtkBox::new(Orientation::Vertical, 3);
    let title = Label::new(Some("󰚰  Soberano Update — Sistema, Projeto & AppImages"));
    title.add_css_class("sysup-title");
    title.set_halign(gtk4::Align::Start);
    let cpu_summary = init_conf.cpu_summary();
    let sub = Label::new(Some(&format!("Alvo nativo: {cpu_summary}")));
    sub.add_css_class("sysup-sub");
    sub.set_halign(gtk4::Align::Start);
    hdr_box.append(&title);
    hdr_box.append(&sub);
    shell.append(&hdr_box);

    // Top Tab Switcher (Sistema & Projeto | AppImages)
    let tab_bar = GtkBox::new(Orientation::Horizontal, 4);
    tab_bar.add_css_class("sysup-tabs");
    tab_bar.set_homogeneous(true);

    let btn_tab_sys = Button::with_label("󰚰  Sistema & Projeto");
    btn_tab_sys.add_css_class("sysup-tab-btn");
    let btn_tab_ai = Button::with_label("󰏖  AppImages");
    btn_tab_ai.add_css_class("sysup-tab-btn");
    tab_bar.append(&btn_tab_sys);
    tab_bar.append(&btn_tab_ai);
    shell.append(&tab_bar);

    let pages_stack = Stack::new();
    pages_stack.set_transition_type(StackTransitionType::Crossfade);
    pages_stack.set_transition_duration(150);
    pages_stack.set_vhomogeneous(false);
    pages_stack.set_hhomogeneous(false);
    pages_stack.set_hexpand(true);

    // Pending Updates Summary Row
    let stats_row = GtkBox::new(Orientation::Horizontal, 8);
    stats_row.add_css_class("sysup-stats");
    stats_row.set_homogeneous(true);

    let make_stat = |label: &str| -> (GtkBox, Label) {
        let b = GtkBox::new(Orientation::Vertical, 1);
        let val = Label::new(Some("..."));
        val.add_css_class("sysup-stat-val");
        let lbl = Label::new(Some(label));
        lbl.add_css_class("sysup-stat-lbl");
        b.append(&val);
        b.append(&lbl);
        (b, val)
    };

    let (b_repo, l_repo) = make_stat("Pacotes Oficiais");
    let (b_aur, l_aur) = make_stat("Pacotes AUR");
    let (b_dot, l_dot) = make_stat("Projeto Soberano");
    stats_row.append(&b_repo);
    stats_row.append(&b_aur);
    stats_row.append(&b_dot);
    main_target.append(&stats_row);

    // Optional Legacy Cleanup Banner (visible whenever any of the 12 retired legacy packages are removable)
    let legacy_row = GtkBox::new(Orientation::Horizontal, 10);
    legacy_row.add_css_class("sysup-legacy");
    legacy_row.set_visible(false);
    let legacy_lbl = Label::new(None);
    legacy_lbl.add_css_class("mode-desc");
    legacy_lbl.set_hexpand(true);
    legacy_lbl.set_halign(gtk4::Align::Start);
    legacy_lbl.set_wrap(true);
    let legacy_btn = Button::with_label("Remover Legados");
    legacy_btn.add_css_class("scope-btn");
    {
        let cw = Rc::clone(&close_window);
        legacy_btn.connect_clicked(move |_| {
            launch_legacy_cleanup_terminal();
            cw();
        });
    }
    legacy_row.append(&legacy_lbl);
    legacy_row.append(&legacy_btn);
    main_target.append(&legacy_row);

    // Optional Strict Orphan Cleanup Banner (visible whenever `pacman -Qdtq` is non-empty)
    let orphan_row = GtkBox::new(Orientation::Horizontal, 10);
    orphan_row.add_css_class("sysup-legacy");
    orphan_row.set_visible(false);
    let orphan_lbl = Label::new(None);
    orphan_lbl.add_css_class("mode-desc");
    orphan_lbl.set_hexpand(true);
    orphan_lbl.set_halign(gtk4::Align::Start);
    orphan_lbl.set_wrap(true);
    let orphan_btn = Button::with_label("Limpar Órfãos");
    orphan_btn.add_css_class("scope-btn");
    {
        let cw = Rc::clone(&close_window);
        orphan_btn.connect_clicked(move |_| {
            launch_orphan_cleanup_terminal();
            cw();
        });
    }
    orphan_row.append(&orphan_lbl);
    orphan_row.append(&orphan_btn);
    main_target.append(&orphan_row);

    // Fetch pending stats, legacy packages & autonomous status off the UI thread
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(fetch_pending_counts());
    });

    // Mode Selection Cards
    let conf_state = Rc::new(RefCell::new(init_conf));
    let mode_buttons: Rc<RefCell<Vec<(Button, UpdateMode)>>> = Rc::new(RefCell::new(Vec::new()));

    let mode_specs: &[(UpdateMode, &str, &str, &str)] = &[
        (
            UpdateMode::Fast,
            "⚡  Pré-compilado (Binários + Projeto)",
            "1–2 min",
            "pacman -Syu + AUR + sync do Soberano usando binários portáteis verificados.",
        ),
        (
            UpdateMode::Aur,
            "󱘗  Parcial / Híbrido (AUR + Suíte Rust)",
            "5–15 min",
            "pacman -Syu + recompila AUR e toda a suíte Rust do Soberano nativamente na sua CPU.",
        ),
        (
            UpdateMode::Source,
            "󰣇  Compilação Máxima (Gentoo-Style Source)",
            "15–45+ min",
            "Compila pacotes oficiais via pkgctl/makepkg -march=native + AUR + suíte Rust completa.",
        ),
    ];

    let scope_row = GtkBox::new(Orientation::Horizontal, 8);
    let scope_lbl = Label::new(Some("Escopo Source:"));
    scope_lbl.add_css_class("sysup-sub");
    scope_lbl.set_hexpand(true);
    scope_lbl.set_halign(gtk4::Align::Start);

    let btn_scope_desk = Button::with_label("Stack Desktop");
    btn_scope_desk.add_css_class("scope-btn");
    let btn_scope_all = Button::with_label("Todo o Sistema");
    btn_scope_all.add_css_class("scope-btn");
    scope_row.append(&scope_lbl);
    scope_row.append(&btn_scope_desk);
    scope_row.append(&btn_scope_all);

    // Automation, Schedule & Autonomous Mode Card
    let sched_card = GtkBox::new(Orientation::Vertical, 7);
    sched_card.add_css_class("sysup-card");

    let sched_top = GtkBox::new(Orientation::Horizontal, 8);
    let sched_lbl = Label::new(Some("󰥔  Automação & Horário"));
    sched_lbl.add_css_class("sysup-section-lbl");
    sched_lbl.set_hexpand(true);
    sched_lbl.set_halign(gtk4::Align::Start);

    let btn_sch_manual = Button::with_label("Manual");
    let btn_sch_periodic = Button::with_label("Auto (2h)");
    let btn_sch_daily = Button::with_label("Diário");
    for b in [&btn_sch_manual, &btn_sch_periodic, &btn_sch_daily] {
        b.add_css_class("scope-btn");
    }
    sched_top.append(&sched_lbl);
    sched_top.append(&btn_sch_manual);
    sched_top.append(&btn_sch_periodic);
    sched_top.append(&btn_sch_daily);
    sched_card.append(&sched_top);

    // Daily Time Picker Row
    let time_row = GtkBox::new(Orientation::Horizontal, 8);
    let time_lbl = Label::new(Some("Horário diário (24h):"));
    time_lbl.add_css_class("sysup-sub");
    time_lbl.set_hexpand(true);
    time_lbl.set_halign(gtk4::Align::Start);

    let time_entry = Entry::new();
    time_entry.add_css_class("time-entry");
    time_entry.set_width_chars(6);
    time_entry.set_max_length(5);
    time_entry.set_text(&conf_state.borrow().auto_time);

    time_row.append(&time_lbl);
    time_row.append(&time_entry);
    for preset in ["04:00", "12:00", "20:00"] {
        let pbtn = Button::with_label(preset);
        pbtn.add_css_class("scope-btn");
        let te = time_entry.clone();
        pbtn.connect_clicked(move |_| {
            te.set_text(preset);
        });
        time_row.append(&pbtn);
    }
    sched_card.append(&time_row);

    let sched_foot = GtkBox::new(Orientation::Horizontal, 8);
    let notify_chk = CheckButton::with_label("Notificar Arch/AUR no horário (sem sudo)");
    notify_chk.add_css_class("sysup-sub");
    notify_chk.set_active(conf_state.borrow().notify_sys);
    notify_chk.set_hexpand(true);

    let btn_save_prefs = Button::with_label("Salvar Preferências");
    btn_save_prefs.add_css_class("scope-btn");
    sched_foot.append(&notify_chk);
    sched_foot.append(&btn_save_prefs);
    sched_card.append(&sched_foot);

    let sched_status = Label::new(Some(
        "Automático atualiza o Soberano no perfil escolhido (compilando se Parcial/Máxima).",
    ));
    sched_status.add_css_class("sysup-sub");
    sched_status.set_halign(gtk4::Align::Start);
    sched_status.set_wrap(true);
    sched_card.append(&sched_status);

    // Opt-in Autonomous Headless System Update section (1× password setup, zero wildcards)
    let auto_sep = GtkBox::new(Orientation::Horizontal, 0);
    auto_sep.add_css_class("sysup-auto-sep");
    sched_card.append(&auto_sep);

    let auto_row = GtkBox::new(Orientation::Horizontal, 6);
    let auto_lbl = Label::new(Some("󰒃  Modo Autônomo (Sistema)"));
    auto_lbl.add_css_class("sysup-section-lbl");
    auto_lbl.set_halign(gtk4::Align::Start);

    let auto_badge = Label::new(Some("..."));
    auto_badge.add_css_class("sysup-badge-off");

    let auto_spacer = GtkBox::new(Orientation::Horizontal, 0);
    auto_spacer.set_hexpand(true);

    let btn_auto_enable = Button::with_label("Ativar (1× senha)");
    btn_auto_enable.add_css_class("scope-btn");
    btn_auto_enable.set_visible(false);
    btn_auto_enable.set_tooltip_text(Some(
        "Pede senha 1 única vez para instalar o helper endurecido e atualizar o sistema oficial + Soberano no agendador",
    ));

    let btn_auto_now = Button::with_label("Rodar Agora");
    btn_auto_now.add_css_class("scope-btn");
    btn_auto_now.set_visible(false);
    btn_auto_now.set_tooltip_text(Some(
        "Dispara soberano-sysup-auto.service em segundo plano sem pedir senha",
    ));

    let btn_auto_log = Button::with_label("Log");
    btn_auto_log.add_css_class("scope-btn");
    btn_auto_log.set_visible(false);

    let btn_auto_disable = Button::with_label("Revogar");
    btn_auto_disable.add_css_class("scope-btn");
    btn_auto_disable.add_css_class("danger-btn");
    btn_auto_disable.set_visible(false);
    btn_auto_disable.set_tooltip_text(Some(
        "Remove o helper root, a regra sudoers e o timer autônomo de sistema",
    ));

    auto_row.append(&auto_lbl);
    auto_row.append(&auto_badge);
    auto_row.append(&auto_spacer);
    auto_row.append(&btn_auto_enable);
    auto_row.append(&btn_auto_now);
    auto_row.append(&btn_auto_log);
    auto_row.append(&btn_auto_disable);
    sched_card.append(&auto_row);

    let auto_desc = Label::new(Some(
        "Verificando estado do modo autônomo de sistema...",
    ));
    auto_desc.add_css_class("sysup-sub");
    auto_desc.set_halign(gtk4::Align::Start);
    auto_desc.set_wrap(true);
    sched_card.append(&auto_desc);

    {
        let cs = Rc::clone(&conf_state);
        let te = time_entry.clone();
        let nc = notify_chk.clone();
        let cw = Rc::clone(&close_window);
        btn_auto_enable.connect_clicked(move |_| {
            {
                let mut cur = cs.borrow_mut();
                cur.auto_time = te.text().to_string();
                cur.notify_sys = nc.is_active();
                if cur.auto_mode == AutoSchedule::Manual {
                    cur.auto_mode = AutoSchedule::Daily;
                }
            }
            let snap = cs.borrow().clone();
            let _ = apply_preferences(&snap);
            launch_enable_auto_terminal(&snap);
            cw();
        });
    }
    {
        let cw = Rc::clone(&close_window);
        btn_auto_disable.connect_clicked(move |_| {
            launch_disable_auto_terminal();
            cw();
        });
    }
    {
        let cw = Rc::clone(&close_window);
        btn_auto_log.connect_clicked(move |_| {
            launch_auto_log_terminal();
            cw();
        });
    }
    {
        let desc = auto_desc.clone();
        btn_auto_now.connect_clicked(move |_| match auto::trigger_auto_now_non_interactive() {
            Ok(()) => {
                desc.remove_css_class("sysup-status-err");
                desc.remove_css_class("sysup-sub");
                desc.add_css_class("sysup-status-ok");
                desc.set_text("✓ Atualização autônoma disparada em segundo plano (sem senha).");
            }
            Err(err) => {
                desc.remove_css_class("sysup-status-ok");
                desc.remove_css_class("sysup-sub");
                desc.add_css_class("sysup-status-err");
                desc.set_text(&err);
            }
        });
    }

    let sync_ui_selection = {
        let cs = Rc::clone(&conf_state);
        let mode_buttons = Rc::clone(&mode_buttons);
        let scope_row = scope_row.clone();
        let b_desk = btn_scope_desk.clone();
        let b_all = btn_scope_all.clone();
        let b_man = btn_sch_manual.clone();
        let b_per = btn_sch_periodic.clone();
        let b_day = btn_sch_daily.clone();
        let t_row = time_row.clone();
        Rc::new(move || {
            let cur = cs.borrow();
            for (btn, m) in mode_buttons.borrow().iter() {
                if *m == cur.mode {
                    btn.add_css_class("selected");
                } else {
                    btn.remove_css_class("selected");
                }
            }
            scope_row.set_visible(cur.mode == UpdateMode::Source);
            if cur.scope == RebuildScope::Desktop {
                b_desk.add_css_class("selected");
                b_all.remove_css_class("selected");
            } else {
                b_desk.remove_css_class("selected");
                b_all.add_css_class("selected");
            }
            for (btn, kind) in [
                (&b_man, AutoSchedule::Manual),
                (&b_per, AutoSchedule::Periodic),
                (&b_day, AutoSchedule::Daily),
            ] {
                if cur.auto_mode == kind {
                    btn.add_css_class("selected");
                } else {
                    btn.remove_css_class("selected");
                }
            }
            t_row.set_visible(cur.auto_mode == AutoSchedule::Daily);
        })
    };

    for &(mode, title_txt, time_txt, desc_txt) in mode_specs {
        let btn = Button::new();
        btn.add_css_class("mode-btn");

        let box_in = GtkBox::new(Orientation::Vertical, 3);
        let top = GtkBox::new(Orientation::Horizontal, 8);
        let lbl_t = Label::new(Some(title_txt));
        lbl_t.add_css_class("mode-title");
        lbl_t.set_hexpand(true);
        lbl_t.set_halign(gtk4::Align::Start);
        let lbl_tm = Label::new(Some(time_txt));
        lbl_tm.add_css_class("mode-time");
        top.append(&lbl_t);
        top.append(&lbl_tm);

        let lbl_d = Label::new(Some(desc_txt));
        lbl_d.add_css_class("mode-desc");
        lbl_d.set_halign(gtk4::Align::Start);
        lbl_d.set_wrap(true);

        box_in.append(&top);
        box_in.append(&lbl_d);
        btn.set_child(Some(&box_in));

        {
            let cs = Rc::clone(&conf_state);
            let sync = Rc::clone(&sync_ui_selection);
            btn.connect_clicked(move |_| {
                cs.borrow_mut().mode = mode;
                sync();
            });
        }

        mode_buttons.borrow_mut().push((btn.clone(), mode));
        modes_target.append(&btn);
    }

    {
        let cs = Rc::clone(&conf_state);
        let sync = Rc::clone(&sync_ui_selection);
        btn_scope_desk.connect_clicked(move |_| {
            cs.borrow_mut().scope = RebuildScope::Desktop;
            sync();
        });
    }
    {
        let cs = Rc::clone(&conf_state);
        let sync = Rc::clone(&sync_ui_selection);
        btn_scope_all.connect_clicked(move |_| {
            cs.borrow_mut().scope = RebuildScope::All;
            sync();
        });
    }
    for (btn, kind) in [
        (&btn_sch_manual, AutoSchedule::Manual),
        (&btn_sch_periodic, AutoSchedule::Periodic),
        (&btn_sch_daily, AutoSchedule::Daily),
    ] {
        let cs = Rc::clone(&conf_state);
        let sync = Rc::clone(&sync_ui_selection);
        btn.connect_clicked(move |_| {
            cs.borrow_mut().auto_mode = kind;
            sync();
        });
    }

    {
        let cs = Rc::clone(&conf_state);
        let te = time_entry.clone();
        let nc = notify_chk.clone();
        let st_lbl = sched_status.clone();
        btn_save_prefs.connect_clicked(move |_| {
            {
                let mut cur = cs.borrow_mut();
                cur.auto_time = te.text().to_string();
                cur.notify_sys = nc.is_active();
            }
            let snapshot = cs.borrow().clone();
            match apply_preferences(&snapshot) {
                Ok(msg) => {
                    if let Ok(norm) = parse_hhmm(&snapshot.auto_time) {
                        te.set_text(&norm);
                        cs.borrow_mut().auto_time = norm;
                    }
                    st_lbl.remove_css_class("sysup-status-err");
                    st_lbl.remove_css_class("sysup-sub");
                    st_lbl.add_css_class("sysup-status-ok");
                    st_lbl.set_text(&msg);
                }
                Err(err) => {
                    st_lbl.remove_css_class("sysup-status-ok");
                    st_lbl.remove_css_class("sysup-sub");
                    st_lbl.add_css_class("sysup-status-err");
                    st_lbl.set_text(&err);
                }
            }
        });
    }

    if is_cards_row {
        sys_page.append(&modes_row);
        sys_page.append(&scope_row);
    } else {
        modes_target.append(&scope_row);
    }
    if sysup_layout == "minimal" {
        sched_card.set_visible(false);
    }
    main_target.append(&sched_card);
    if is_wide {
        if sysup_layout == "split-flipped" {
            wide_split.append(&right_col);
            wide_split.append(&left_col);
        } else {
            wide_split.append(&left_col);
            wide_split.append(&right_col);
        }
        sys_page.append(&wide_split);
    }
    sync_ui_selection();

    // Populate pending stats, legacy banner & autonomous status once worker finishes
    {
        let l_repo = l_repo.clone();
        let l_aur = l_aur.clone();
        let l_dot = l_dot.clone();
        let sub_lbl = sub.clone();
        let cpu_s = cpu_summary.clone();
        let leg_row = legacy_row.clone();
        let leg_lbl = legacy_lbl.clone();
        let orph_row = orphan_row.clone();
        let orph_lbl = orphan_lbl.clone();
        let orph_btn = orphan_btn.clone();
        let a_badge = auto_badge.clone();
        let a_desc = auto_desc.clone();
        let b_en = btn_auto_enable.clone();
        let b_now = btn_auto_now.clone();
        let b_log = btn_auto_log.clone();
        let b_dis = btn_auto_disable.clone();
        let n_chk = notify_chk.clone();
        glib::timeout_add_local(Duration::from_millis(80), move || {
            if let Ok(st) = rx.try_recv() {
                l_repo.set_text(&st.repo_count.to_string());
                l_aur.set_text(&st.aur_count.to_string());
                l_dot.set_text(&st.dot_count.to_string());
                sub_lbl.set_text(&format!("Alvo nativo: {cpu_s} • Soberano {}", st.soberano_ver));
                if !st.legacy_pkgs.is_empty() {
                    leg_lbl.set_text(&format!(
                        "Legados substituídos pela suíte Rust prontos para remoção segura: {}",
                        st.legacy_pkgs.join(", ")
                    ));
                    leg_row.set_visible(true);
                }
                if !st.orphan_pkgs.is_empty() {
                    let preview = if st.orphan_pkgs.len() > 6 {
                        format!(
                            "{} (+{} mais)",
                            st.orphan_pkgs[..6].join(", "),
                            st.orphan_pkgs.len() - 6
                        )
                    } else {
                        st.orphan_pkgs.join(", ")
                    };
                    orph_lbl.set_text(&format!(
                        "Órfãos do Arch sem dependentes (optdepends preservados): {preview}"
                    ));
                    orph_btn.set_label(&format!("Limpar Órfãos ({})", st.orphan_pkgs.len()));
                    orph_row.set_visible(true);
                }
                let has_log = Path::new(auto::LOG_PATH)
                    .metadata()
                    .map(|m| m.len() > 0)
                    .unwrap_or(false);
                b_log.set_visible(has_log);

                if st.auto_status.is_fully_active() {
                    a_badge.set_text(if st.auto_status.service_running {
                        "RODANDO"
                    } else {
                        "ATIVO"
                    });
                    a_badge.remove_css_class("sysup-badge-off");
                    a_badge.add_css_class("sysup-badge-on");
                    b_en.set_visible(false);
                    b_now.set_visible(true);
                    b_dis.set_visible(true);
                    n_chk.set_visible(false);

                    let detail = if st.auto_status.service_running {
                        "Executando ciclo autônomo em segundo plano agora...".to_string()
                    } else if let Some(lr) = &st.auto_status.last_run {
                        format!("Última execução [{}]: {}", lr.status, lr.summary)
                    } else {
                        "Ativo: sistema oficial + Soberano no agendador (adia em jogos/bateria; nunca reinicia sozinho).".to_string()
                    };
                    a_desc.set_text(&detail);
                } else {
                    a_badge.set_text("DESATIVADO");
                    a_badge.remove_css_class("sysup-badge-on");
                    a_badge.add_css_class("sysup-badge-off");
                    b_en.set_visible(true);
                    b_now.set_visible(false);
                    b_dis.set_visible(false);
                    n_chk.set_visible(true);
                    a_desc.set_text(
                        "Opcional: pede senha 1× na ativação para atualizar Arch/CachyOS + Soberano sozinho (adia em jogos/bateria; revogável em 1 clique).",
                    );
                }
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }

    let save_chk = CheckButton::with_label("Salvar este perfil como padrão ao iniciar");
    save_chk.add_css_class("sysup-sub");
    sys_page.append(&save_chk);

    // Bottom Actions
    let actions = GtkBox::new(Orientation::Horizontal, 8);
    let btn_cancel = Button::with_label("Cancelar");
    btn_cancel.add_css_class("action-cancel");
    {
        let cw = Rc::clone(&close_window);
        btn_cancel.connect_clicked(move |_| cw());
    }

    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    let btn_proj = Button::with_label("󰚰  Só Soberano");
    btn_proj.add_css_class("action-secondary");
    btn_proj.set_tooltip_text(Some(
        "Atualiza apenas o projeto Soberano e recompila as ferramentas Rust conforme o perfil (sem pacman/sudo)",
    ));
    {
        let cw = Rc::clone(&close_window);
        let cs = Rc::clone(&conf_state);
        let sc = save_chk.clone();
        btn_proj.connect_clicked(move |_| {
            let cur = cs.borrow();
            launch_update_terminal(cur.mode, cur.scope, true, sc.is_active());
            cw();
        });
    }

    let btn_start = Button::with_label("󰐊  Atualizar Tudo");
    btn_start.add_css_class("action-start");
    btn_start.set_tooltip_text(Some(
        "Atualiza Arch Linux, AUR e o projeto Soberano usando o perfil selecionado",
    ));
    {
        let cw = Rc::clone(&close_window);
        let cs = Rc::clone(&conf_state);
        let sc = save_chk.clone();
        btn_start.connect_clicked(move |_| {
            let cur = cs.borrow();
            launch_update_terminal(cur.mode, cur.scope, false, sc.is_active());
            cw();
        });
    }

    actions.append(&btn_cancel);
    actions.append(&spacer);
    actions.append(&btn_proj);
    actions.append(&btn_start);
    sys_page.append(&actions);

    let close_for_ai: Rc<dyn Fn()> = close_window.clone();
    let (ai_page, refresh_appimages) =
        appimage_ui::build_appimage_tab(&window, &btn_tab_ai, close_for_ai);

    pages_stack.add_named(&sys_page, Some("system"));
    pages_stack.add_named(&ai_page, Some("appimages"));
    shell.append(&pages_stack);

    let select_tab: Rc<dyn Fn(&str)> = {
        let stack = pages_stack.clone();
        let b_sys = btn_tab_sys.clone();
        let b_ai = btn_tab_ai.clone();
        let ref_ai = Rc::clone(&refresh_appimages);
        Rc::new(move |name: &str| {
            stack.set_visible_child_name(name);
            if name == "appimages" {
                b_sys.remove_css_class("selected");
                b_ai.add_css_class("selected");
                ref_ai();
            } else {
                b_ai.remove_css_class("selected");
                b_sys.add_css_class("selected");
            }
        })
    };

    {
        let sel = Rc::clone(&select_tab);
        btn_tab_sys.connect_clicked(move |_| sel("system"));
    }
    {
        let sel = Rc::clone(&select_tab);
        btn_tab_ai.connect_clicked(move |_| sel("appimages"));
    }
    select_tab(if start_on_appimages {
        "appimages"
    } else {
        "system"
    });

    let key_ctrl = EventControllerKey::new();
    {
        let cw = Rc::clone(&close_window);
        let sel = Rc::clone(&select_tab);
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            if key == gdk::Key::Escape {
                cw();
                return glib::Propagation::Stop;
            }
            if mods.contains(gdk::ModifierType::CONTROL_MASK) {
                if key == gdk::Key::_1 {
                    sel("system");
                    return glib::Propagation::Stop;
                }
                if key == gdk::Key::_2 {
                    sel("appimages");
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
    }
    window.add_controller(key_ctrl);

    let click_ctrl = GestureClick::new();
    {
        let cw = Rc::clone(&close_window);
        let shell_ref = shell.clone();
        let backdrop_ref = backdrop.clone();
        click_ctrl.connect_pressed(move |_, _, x, y| {
            if let Some(bounds) = shell_ref.compute_bounds(&backdrop_ref) {
                if !bounds.contains_point(&Point::new(x as f32, y as f32)) {
                    cw();
                }
            }
        });
    }
    backdrop.add_controller(click_ctrl);

    backdrop.append(&shell);
    window.set_child(Some(&backdrop));

    if let Ok(listener) = UnixListener::bind(&sock_path) {
        let sock_clone = sock_path.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stream.is_ok() {
                    let sock_main = sock_clone.clone();
                    glib::MainContext::default().invoke(move || {
                        let _ = fs::remove_file(&sock_main);
                        if let Some(app_main) = gtk4::gio::Application::default() {
                            app_main.quit();
                        }
                    });
                    break;
                }
            }
        });
    }

    window.present();
}

fn parse_opt_value(args: &[String], flag: &str) -> Option<String> {
    let prefix = format!("{flag}=");
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            return args.get(i + 1).cloned();
        }
        if let Some(rest) = args[i].strip_prefix(&prefix) {
            return Some(rest.to_string());
        }
        i += 1;
    }
    None
}

fn exit_from_result(res: Result<(), String>) -> glib::ExitCode {
    match res {
        Ok(()) => glib::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("soberano-sysup-rs: {e}");
            glib::ExitCode::FAILURE
        }
    }
}

fn main() -> glib::ExitCode {
    soberano_theme_style::init_fast_gtk_env();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("soberano-sysup-rs — Native Update, Scheduler & Autonomous Center for Soberano");
        println!("Usage: soberano-sysup-rs [OPTIONS]");
        println!("  --cli                      Interactive terminal menu");
        println!("  --appimages                Open GUI directly on the AppImages manager tab");
        println!("  --integrate-appimage PATH  Integrate an .AppImage into desktop launcher (--in-place, --dir DIR, --bin, --github OWNER/REPO)");
        println!("  --appimages-list           List integrated and loose .AppImage files");
        println!("  --appimages-check          Check GitHub Releases updates for integrated AppImages");
        println!("  --appimages-update [SLUG]  Update one or all AppImages with atomic .prev rollback");
        println!("  --appimages-rollback SLUG  Restore previous .prev backup for an AppImage");
        println!("  --appimages-remove SLUG    Remove integrated AppImage (--keep-binary to preserve file)");
        println!("  --auto-status              Show autonomous system updater status");
        println!("  --install-auto-helper      Install root-owned helper, visudo rule & systemd timer (requires sudo)");
        println!("  --uninstall-auto-helper    Revoke & remove autonomous helper, sudoers & timer (requires sudo)");
        println!("  --helper-run-auto          Run headless autonomous cycle (--dry-run supported)");
        println!("  --helper-pacman-syu        Run signed official pacman -Syu (root helper)");
        println!("  --helper-trigger-now       Start soberano-sysup-auto.service asynchronously (root helper)");
        println!("  --helper-sync-schedule     Sync validated schedule from user system.conf (root helper)");
        println!("  --version                  Show version");
        return glib::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("soberano-sysup-rs {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--auto-status") {
        auto::print_auto_status();
        return glib::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--appimages-list") {
        return exit_from_result(appimage::cli_list());
    }
    if args.iter().any(|a| a == "--appimages-check") {
        return exit_from_result(appimage::cli_check());
    }
    if args.iter().any(|a| a == "--appimages-update") {
        let slug = parse_opt_value(&args, "--appimages-update")
            .filter(|s| !s.starts_with("--"));
        return exit_from_result(appimage::cli_update(slug.as_deref()));
    }
    if let Some(slug) = parse_opt_value(&args, "--appimages-rollback") {
        return exit_from_result(appimage::rollback_appimage(&slug).map(|e| {
            println!("✓ Rollback concluído: {} ({})", e.name, e.exec_path.display());
        }));
    }
    if let Some(slug) = parse_opt_value(&args, "--appimages-remove") {
        let delete_bin = !args.iter().any(|a| a == "--keep-binary");
        return exit_from_result(appimage::uninstall_appimage(&slug, delete_bin).map(|name| {
            println!("✓ {name} removido do Soberano.");
        }));
    }
    if let Some(ai_path) = parse_opt_value(&args, "--integrate-appimage") {
        let opts = appimage::IntegrateOptions {
            in_place: args.iter().any(|a| a == "--in-place"),
            custom_install_dir: parse_opt_value(&args, "--dir").map(PathBuf::from),
            create_bin_symlink: args.iter().any(|a| a == "--bin"),
            github_repo_override: parse_opt_value(&args, "--github"),
            asset_pattern_override: parse_opt_value(&args, "--pattern"),
        };
        return exit_from_result(
            appimage::integrate_appimage(Path::new(&ai_path), opts).map(|e| {
                println!(
                    "✓ {} integrado ({}) -> {}",
                    e.name,
                    e.slug,
                    e.desktop_path.display()
                );
            }),
        );
    }
    if args.iter().any(|a| a == "--helper-pacman-syu") {
        return exit_from_result(auto::helper_pacman_syu());
    }
    if args.iter().any(|a| a == "--helper-trigger-now") {
        return exit_from_result(auto::helper_trigger_now());
    }
    if args.iter().any(|a| a == "--helper-sync-schedule") {
        return exit_from_result(auto::helper_sync_schedule());
    }
    if args.iter().any(|a| a == "--helper-run-auto") {
        let dry = args.iter().any(|a| a == "--dry-run");
        return exit_from_result(auto::helper_run_auto(dry));
    }
    if args.iter().any(|a| a == "--install-auto-helper") {
        let user = parse_opt_value(&args, "--user");
        let mode = parse_opt_value(&args, "--mode")
            .map(|v| UpdateMode::parse(&v))
            .unwrap_or(UpdateMode::Fast);
        let scope = parse_opt_value(&args, "--scope")
            .map(|v| RebuildScope::parse(&v))
            .unwrap_or(RebuildScope::Desktop);
        let schedule = parse_opt_value(&args, "--schedule")
            .map(|v| AutoSchedule::parse(&v))
            .unwrap_or(AutoSchedule::Daily);
        let time = parse_opt_value(&args, "--time").unwrap_or_else(|| "04:00".to_string());
        return exit_from_result(auto::install_auto_helper(
            user.as_deref(),
            mode,
            scope,
            schedule,
            &time,
        ));
    }
    if args.iter().any(|a| a == "--uninstall-auto-helper") {
        return exit_from_result(auto::uninstall_auto_helper());
    }
    if args.iter().any(|a| a == "--cli") || std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return run_cli();
    }

    if std::env::var_os("GTK_A11Y").is_none() {
        std::env::set_var("GTK_A11Y", "none");
    }

    let sock_path = socket_path();
    if let Ok(mut stream) = UnixStream::connect(&sock_path) {
        let _ = stream.write_all(b"toggle\n");
        return glib::ExitCode::SUCCESS;
    }
    let _ = fs::remove_file(&sock_path);

    let start_on_appimages = args.iter().any(|a| a == "--appimages");
    let app = Application::builder().application_id(APP_ID).build();
    let sock_for_ui = sock_path.clone();
    app.connect_activate(move |app| {
        build_ui(app, sock_for_ui.clone(), start_on_appimages);
    });
    let code = app.run_with_args::<&str>(&[]);
    let _ = fs::remove_file(&sock_path);
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hhmm_validates_and_normalizes() {
        assert_eq!(parse_hhmm("4:00").unwrap(), "04:00");
        assert_eq!(parse_hhmm("04:05").unwrap(), "04:05");
        assert_eq!(parse_hhmm("23:59").unwrap(), "23:59");
        assert_eq!(parse_hhmm("00:00").unwrap(), "00:00");
        assert!(parse_hhmm("24:00").is_err());
        assert!(parse_hhmm("12:60").is_err());
        assert!(parse_hhmm("4:5").is_err());
        assert!(parse_hhmm("abc").is_err());
    }

    #[test]
    fn timer_override_resets_periodic_fields_and_sets_calendar() {
        let conf = build_timer_override_conf("20:30").unwrap();
        assert!(conf.contains("OnBootSec=\n"));
        assert!(conf.contains("OnUnitActiveSec=\n"));
        assert!(conf.contains("OnCalendar=*-*-* 20:30:00\n"));
        assert!(conf.contains("Persistent=true\n"));
        assert!(build_timer_override_conf("99:00").is_err());
    }

    #[test]
    fn system_conf_roundtrip_preserves_profile_and_schedule() {
        let orig = SystemConf {
            install_profile: "full".to_string(),
            mode: UpdateMode::Aur,
            scope: RebuildScope::All,
            auto_mode: AutoSchedule::Daily,
            auto_time: "03:30".to_string(),
            notify_sys: false,
            cpu_arch: "znver3".to_string(),
            host_arch: "x86_64".to_string(),
            safe_jobs: "16".to_string(),
        };
        let rendered = render_system_conf(&orig);
        assert!(rendered.contains("BUILD_MODE=\"partial\""));
        assert!(rendered.contains("SYSUP_DEFAULT_MODE=\"aur\""));
        let parsed = parse_system_conf_str(&rendered, AutoSchedule::Manual);
        assert_eq!(parsed, orig);
    }

    #[test]
    fn legacy_build_mode_only_maps_to_update_mode() {
        let raw = "BUILD_MODE=\"source\"\n";
        let parsed = parse_system_conf_str(raw, AutoSchedule::Periodic);
        assert_eq!(parsed.mode, UpdateMode::Source);
        assert_eq!(parsed.auto_mode, AutoSchedule::Periodic);
    }

    #[test]
    fn css_has_zero_hardcoded_hex_outside_matugen_defines() {
        let css = build_css();
        for line in css.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("@define-color") {
                continue;
            }
            assert!(
                !trimmed.contains('#'),
                "unexpected hardcoded hex in sysup GUI CSS: {trimmed}"
            );
        }
        assert!(css.contains(".sysup-shell"));
        assert!(css.contains("@accent_color"));
    }
}
