//! Event-driven and zero-spawn native system backends:
//! - Hyprland IPC (`.socket.sock` + `.socket2.sock` push events)
//! - Pure `/proc` + `statvfs` + `/sys/class/power_supply` + `/sys/class/net` metrics
//! - Audio state + OSD control (`soberano-audiod` / `wpctl`)
//! - Async Open-Meteo weather cache
//! - `[[modules.custom]]` poll & watch runners (Waybar JSON + plain text, zombie-free)
//! - `inotify` live reload of `config.toml`, `matugen-colors.json`, and `styles/*.scss`
//! - Control UNIX socket (`$XDG_RUNTIME_DIR/soberano-bar.sock`) for instant reload & OSD.

use crate::config::{cache_dir, config_dir, home_dir, load_live_config, runtime_dir, wayle_config_path, CustomModuleCfg};
use crate::dbus::{DbusCmd, DbusHandle};
use crate::state::{ActivePopup, CustomOutput, OsdState, ShellState, WorkspaceInfo};
use chrono::{Datelike, Local};
use smithay_client_toolkit::reexports::calloop::ping::Ping;
use std::collections::{BTreeMap, HashMap};
use std::ffi::CString;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub fn control_socket_path() -> PathBuf {
    runtime_dir().join("soberano-bar.sock")
}

fn hypr_socket_path(sock2: bool) -> Option<PathBuf> {
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    if sig.trim().is_empty() {
        return None;
    }
    let name = if sock2 { ".socket2.sock" } else { ".socket.sock" };
    let p = runtime_dir().join("hypr").join(&sig).join(name);
    if p.exists() {
        return Some(p);
    }
    let fallback = PathBuf::from("/tmp/hypr").join(&sig).join(name);
    if fallback.exists() {
        return Some(fallback);
    }
    None
}

pub fn hypr_query(cmd: &str) -> Option<String> {
    let path = hypr_socket_path(false)?;
    let mut stream = UnixStream::connect(path).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    stream.write_all(cmd.as_bytes()).ok()?;
    let mut out = String::new();
    stream.read_to_string(&mut out).ok()?;
    Some(out)
}

pub fn hypr_switch_workspace_id(id: i32) {
    let lua_cmd = format!("eval hl.dispatch(hl.dsp.focus({{ workspace = {id} }}))");
    let ok = hypr_query(&lua_cmd)
        .map(|r| {
            let t = r.trim();
            t == "ok" || (!t.is_empty() && !t.contains("error") && !t.contains("unknown"))
        })
        .unwrap_or(false);
    if !ok {
        let _ = hypr_query(&format!("dispatch workspace {id}"));
    }
}

pub fn hypr_switch_workspace_rel(rel: &str) {
    let safe: String = rel
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '~'))
        .collect();
    if safe.is_empty() {
        return;
    }
    let lua_cmd = format!("eval hl.dispatch(hl.dsp.focus({{ workspace = \"{safe}\" }}))");
    let ok = hypr_query(&lua_cmd)
        .map(|r| {
            let t = r.trim();
            t == "ok" || (!t.is_empty() && !t.contains("error") && !t.contains("unknown"))
        })
        .unwrap_or(false);
    if !ok {
        let _ = hypr_query(&format!("dispatch workspace {safe}"));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayWindowMatch {
    NotFound,
    AlreadyFocused,
    Unfocused(String), // validated hex window address (e.g. "0x56...")
}

/// Finds a mapped Hyprland client matching a systray item's `id` or `title`.
/// Allows left-clicking tray icons (like Discord on another workspace) to jump
/// straight to their window on Hyprland where Electron lacks cross-workspace self-focus.
pub fn hypr_find_tray_window(app_id: &str, app_title: &str) -> TrayWindowMatch {
    let Some(clients_raw) = hypr_query("j/clients") else {
        return TrayWindowMatch::NotFound;
    };
    let Ok(clients) = serde_json::from_str::<Vec<serde_json::Value>>(&clients_raw) else {
        return TrayWindowMatch::NotFound;
    };
    let active_addr = hypr_query("j/activewindow")
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.get("address").and_then(|a| a.as_str()).map(|s| s.to_string()))
        .unwrap_or_default();

    let id_lc = app_id.trim().to_ascii_lowercase();
    let title_lc = app_title.trim().to_ascii_lowercase();
    let title_first = title_lc
        .split_whitespace()
        .next()
        .filter(|tok| tok.len() >= 4)
        .unwrap_or("");
    let id_tail = id_lc
        .rsplit('.')
        .next()
        .filter(|tok| tok.len() >= 4)
        .unwrap_or("");

    let mut matched_addr: Option<String> = None;
    for pass in 0..2 {
        for c in &clients {
            if !c.get("mapped").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            let addr = c.get("address").and_then(|v| v.as_str()).unwrap_or("");
            if addr.is_empty() || !addr.chars().all(|ch| ch.is_ascii_hexdigit() || ch == 'x' || ch == 'X') {
                continue;
            }
            let cls = c.get("class").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
            let icls = c.get("initialClass").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
            let ttl = c.get("title").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
            let hit = if pass == 0 {
                !id_lc.is_empty() && (cls == id_lc || icls == id_lc)
            } else {
                (!title_first.is_empty() && (cls.contains(title_first) || ttl.contains(title_first)))
                    || (!id_tail.is_empty() && (cls.contains(id_tail) || icls.contains(id_tail)))
            };
            if hit {
                matched_addr = Some(addr.to_string());
                break;
            }
        }
        if matched_addr.is_some() {
            break;
        }
    }

    match matched_addr {
        None => TrayWindowMatch::NotFound,
        Some(addr) if !active_addr.is_empty() && addr.eq_ignore_ascii_case(&active_addr) => {
            TrayWindowMatch::AlreadyFocused
        }
        Some(addr) => TrayWindowMatch::Unfocused(addr),
    }
}

/// Focuses a Hyprland window by validated hex address via Hyprland Lua IPC (with legacy fallback).
pub fn hypr_focus_window_addr(addr: &str) {
    if addr.is_empty() || !addr.chars().all(|c| c.is_ascii_hexdigit() || c == 'x' || c == 'X') {
        return;
    }
    let lua_cmd = format!(
        "eval for _, w in ipairs(hl.get_windows()) do if tostring(w.address) == \"{addr}\" then hl.dispatch(hl.dsp.focus({{ window = w }})) break end end"
    );
    let ok = hypr_query(&lua_cmd)
        .map(|r| {
            let t = r.trim();
            t == "ok" || (!t.is_empty() && !t.contains("error") && !t.contains("unknown"))
        })
        .unwrap_or(false);
    if !ok {
        let _ = hypr_query(&format!("dispatch focuswindow address:{addr}"));
    }
}

pub fn spawn_shell_detached(cmd: &str) {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return;
    }
    let expanded = trimmed.replace("$HOME", &home_dir().to_string_lossy());
    let _ = Command::new("/usr/bin/bash")
        .args(["-c", &expanded])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|mut child| {
            // Reap in a lightweight detached thread so zero zombies ever stay around
            thread::spawn(move || {
                let _ = child.wait();
            });
        });
}

fn refresh_hyprland_state(state: &Arc<Mutex<ShellState>>, ping: &Ping) {
    let ws_raw = hypr_query("j/workspaces");
    let mon_raw = hypr_query("j/monitors");
    let win_raw = hypr_query("j/activewindow");

    let mut workspaces = BTreeMap::new();
    let mut active_by_mon = BTreeMap::new();
    let mut focused_ws = 1i32;

    if let Some(raw) = mon_raw {
        if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
            for m in arr {
                let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let aw = m
                    .get("activeWorkspace")
                    .and_then(|v| v.get("id"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1) as i32;
                let focused = m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false);
                if !name.is_empty() {
                    active_by_mon.insert(name, aw);
                }
                if focused {
                    focused_ws = aw;
                }
            }
        }
    }

    if let Some(raw) = ws_raw {
        if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
            for w in arr {
                let id = w.get("id").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                if id <= 0 {
                    continue;
                }
                let name = w
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let monitor = w
                    .get("monitor")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let windows = w.get("windows").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let active = active_by_mon.get(&monitor).copied() == Some(id) || id == focused_ws;
                workspaces.insert(
                    id,
                    WorkspaceInfo {
                        id,
                        name,
                        monitor,
                        windows,
                        active,
                        urgent: false,
                    },
                );
            }
        }
    }

    let mut title = String::new();
    let mut class = String::new();
    if let Some(raw) = win_raw {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
            class = v.get("class").and_then(|x| x.as_str()).unwrap_or("").to_string();
        }
    }

    if let Ok(mut st) = state.lock() {
        st.workspaces = workspaces;
        st.active_workspace_by_monitor = active_by_mon;
        st.focused_workspace = focused_ws;
        st.active_window.title = title;
        st.active_window.class = class;
        st.bump();
    }
    ping.ping();
}

pub fn spawn_hyprland_watcher(state: Arc<Mutex<ShellState>>, ping: Ping) {
    thread::spawn(move || {
        refresh_hyprland_state(&state, &ping);
        loop {
            let Some(path) = hypr_socket_path(true) else {
                thread::sleep(Duration::from_secs(2));
                continue;
            };
            let Ok(stream) = UnixStream::connect(&path) else {
                thread::sleep(Duration::from_secs(1));
                continue;
            };
            let reader = BufReader::new(stream);
            for line in reader.lines() {
                let Ok(ev) = line else { break };
                let Some((kind, payload)) = ev.split_once(">>") else {
                    continue;
                };
                match kind {
                    "workspace" | "workspacev2" | "focusedmon" | "focusedmonv2"
                    | "createworkspace" | "destroyworkspace" | "moveworkspace"
                    | "openwindow" | "closewindow" | "movewindow" => {
                        if matches!(kind, "workspace" | "workspacev2" | "focusedmon" | "focusedmonv2") {
                            if let Ok(mut st) = state.lock() {
                                if st.popup != ActivePopup::None {
                                    st.popup = ActivePopup::None;
                                }
                            }
                        }
                        refresh_hyprland_state(&state, &ping);
                    }
                    "activewindow" => {
                        if let Some((cls, ttl)) = payload.split_once(',') {
                            if let Ok(mut st) = state.lock() {
                                let win_changed = st.active_window.class != cls
                                    || st.active_window.title != ttl;
                                st.active_window.class = cls.to_string();
                                st.active_window.title = ttl.to_string();
                                // Only dismiss on a genuine window switch — destroying an
                                // exclusive-keyboard popup during resize/submenu recreation makes
                                // Hyprland re-emit `activewindow` for the SAME underlying window.
                                if win_changed && st.popup != ActivePopup::None {
                                    st.popup = ActivePopup::None;
                                    st.hover_popup_action = None;
                                }
                                st.bump();
                            }
                            ping.ping();
                        }
                    }
                    "urgent" => {
                        refresh_hyprland_state(&state, &ping);
                    }
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(500));
        }
    });
}

fn read_cpu_ticks() -> Option<(u64, u64)> {
    let raw = fs::read_to_string("/proc/stat").ok()?;
    let line = raw.lines().next()?;
    let nums: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if nums.len() < 4 {
        return None;
    }
    let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
    let total: u64 = nums.iter().sum();
    Some((idle, total))
}

fn read_meminfo() -> Option<(u8, f32, f32)> {
    let raw = fs::read_to_string("/proc/meminfo").ok()?;
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest.split_whitespace().next()?.parse().ok()?;
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest.split_whitespace().next()?.parse().ok()?;
        }
    }
    if total_kb == 0 {
        return None;
    }
    let used_kb = total_kb.saturating_sub(avail_kb);
    let pct = ((used_kb * 100) / total_kb).min(100) as u8;
    Some((
        pct,
        used_kb as f32 / (1024.0 * 1024.0),
        total_kb as f32 / (1024.0 * 1024.0),
    ))
}

fn read_storage_percent(mount: &str) -> u8 {
    let Ok(cpath) = CString::new(mount) else {
        return 0;
    };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut st) };
    if rc != 0 || st.f_blocks == 0 {
        return 0;
    }
    let total = st.f_blocks as u128;
    let avail = st.f_bavail as u128;
    let used = total.saturating_sub(avail);
    ((used * 100) / total).min(100) as u8
}

fn read_net_bytes() -> (u64, u64, String) {
    let Ok(raw) = fs::read_to_string("/proc/net/dev") else {
        return (0, 0, String::new());
    };
    let mut rx_sum = 0u64;
    let mut tx_sum = 0u64;
    let mut primary_iface = String::new();
    let mut max_bytes = 0u64;
    for line in raw.lines().skip(2) {
        let Some((iface_raw, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface_raw.trim();
        if iface == "lo" || iface.starts_with("docker") || iface.starts_with("virbr") || iface.starts_with("veth") {
            continue;
        }
        let cols: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if cols.len() >= 9 {
            rx_sum = rx_sum.saturating_add(cols[0]);
            tx_sum = tx_sum.saturating_add(cols[8]);
            if cols[0] + cols[8] >= max_bytes {
                max_bytes = cols[0] + cols[8];
                primary_iface = iface.to_string();
            }
        }
    }
    (rx_sum, tx_sum, primary_iface)
}

fn read_sys_network_fallback(iface_hint: &str) -> (String, String, String) {
    let mut kind = "offline".to_string();
    let mut iface = iface_hint.to_string();
    if let Ok(entries) = fs::read_dir("/sys/class/net") {
        for ent in entries.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if name == "lo" || name.starts_with("docker") || name.starts_with("virbr") || name.starts_with("veth") {
                continue;
            }
            let oper = fs::read_to_string(ent.path().join("operstate"))
                .unwrap_or_default()
                .trim()
                .to_string();
            if oper == "up" {
                let is_wifi = ent.path().join("wireless").is_dir();
                kind = if is_wifi { "wifi".into() } else { "wired".into() };
                iface = name;
                if kind == "wired" {
                    break;
                }
            }
        }
    }
    let ip = Command::new("/usr/bin/ip")
        .args(["-4", "-o", "addr", "show", "dev", &iface])
        .stdin(Stdio::null())
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .nth(3)
                .map(|s| s.split('/').next().unwrap_or("").to_string())
        })
        .unwrap_or_default();
    (kind, iface, ip)
}

fn read_battery() -> (bool, u8, bool) {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return (false, 0, false);
    };
    for ent in entries.flatten() {
        let p = ent.path();
        let kind = fs::read_to_string(p.join("type")).unwrap_or_default();
        if kind.trim() != "Battery" {
            continue;
        }
        let cap: u8 = fs::read_to_string(p.join("capacity"))
            .unwrap_or_default()
            .trim()
            .parse()
            .unwrap_or(0);
        let st = fs::read_to_string(p.join("status")).unwrap_or_default();
        let charging = matches!(st.trim(), "Charging" | "Full");
        return (true, cap.min(100), charging);
    }
    (false, 0, false)
}

fn parse_wpctl_volume(raw: &str) -> Option<(u32, bool)> {
    // Example: "Volume: 0.72" or "Volume: 0.72 [MUTED]"
    let muted = raw.contains("MUTED");
    let num = raw
        .split_whitespace()
        .find_map(|tok| tok.parse::<f64>().ok())?;
    Some(((num * 100.0).round().clamp(0.0, 150.0) as u32, muted))
}

pub fn query_audio_state() -> (u32, bool, u32, bool) {
    let sink = Command::new("/usr/bin/wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .stdin(Stdio::null())
        .output()
        .ok()
        .and_then(|o| parse_wpctl_volume(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or((50, false));
    let source = Command::new("/usr/bin/wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        .stdin(Stdio::null())
        .output()
        .ok()
        .and_then(|o| parse_wpctl_volume(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or((100, false));
    (sink.0, sink.1, source.0, source.1)
}

pub fn adjust_volume(state: &Arc<Mutex<ShellState>>, ping: &Ping, delta_pct: i32) {
    let arg = if delta_pct >= 0 {
        format!("{}%+", delta_pct)
    } else {
        format!("{}%-", -delta_pct)
    };
    let _ = Command::new("/usr/bin/wpctl")
        .args(["set-volume", "-l", "1.5", "@DEFAULT_AUDIO_SINK@", &arg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let (sv, sm, srcv, srcm) = query_audio_state();
    if let Ok(mut st) = state.lock() {
        let dur = st.config.osd.duration_ms;
        st.audio.sink_volume = sv;
        st.audio.sink_muted = sm;
        st.audio.source_volume = srcv;
        st.audio.source_muted = srcm;
        if st.config.osd.enabled {
            st.osd = Some(OsdState {
                kind: "volume".into(),
                label: "Volume".into(),
                percent: sv,
                muted: sm,
                expires_at: Instant::now() + Duration::from_millis(dur),
            });
        }
        st.bump();
    }
    ping.ping();
}

pub fn toggle_mute(state: &Arc<Mutex<ShellState>>, ping: &Ping, is_mic: bool) {
    let target = if is_mic {
        "@DEFAULT_AUDIO_SOURCE@"
    } else {
        "@DEFAULT_AUDIO_SINK@"
    };
    let _ = Command::new("/usr/bin/wpctl")
        .args(["set-mute", target, "toggle"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let (sv, sm, srcv, srcm) = query_audio_state();
    if let Ok(mut st) = state.lock() {
        let dur = st.config.osd.duration_ms;
        st.audio.sink_volume = sv;
        st.audio.sink_muted = sm;
        st.audio.source_volume = srcv;
        st.audio.source_muted = srcm;
        if st.config.osd.enabled {
            st.osd = Some(OsdState {
                kind: if is_mic { "mic".into() } else { "volume".into() },
                label: if is_mic { "Microfone".into() } else { "Volume".into() },
                percent: if is_mic { srcv } else { sv },
                muted: if is_mic { srcm } else { sm },
                expires_at: Instant::now() + Duration::from_millis(dur),
            });
        }
        st.bump();
    }
    ping.ping();
}

/// Runs a short-lived probe with a hard timeout so UI/poller threads never hang on a stuck
/// bluetoothctl / nmcli daemon.
fn run_cmd_timeout(program: &str, args: &[&str], timeout_ms: u64) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let mut out = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut out);
                }
                return Some(out);
            }
            Ok(None) => {
                if started.elapsed().as_millis() as u64 >= timeout_ms {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                thread::sleep(Duration::from_millis(12));
            }
            Err(_) => return None,
        }
    }
}

fn query_wifi_enabled() -> Option<bool> {
    let out = run_cmd_timeout("/usr/bin/nmcli", &["radio", "wifi"], 500)?;
    let low = out.to_ascii_lowercase();
    if low.contains("disabled") {
        Some(false)
    } else if low.contains("enabled") {
        Some(true)
    } else {
        None
    }
}

fn query_bluetooth_state() -> Option<(bool, bool)> {
    let has_adapter = fs::read_dir("/sys/class/bluetooth")
        .map(|mut rd| rd.next().is_some())
        .unwrap_or(false);
    if !has_adapter {
        return Some((false, false));
    }
    let enabled = run_cmd_timeout("/usr/bin/bluetoothctl", &["show"], 450)
        .map(|out| {
            out.lines()
                .any(|l| l.trim().eq_ignore_ascii_case("Powered: yes"))
        })
        .unwrap_or(false);
    Some((true, enabled))
}

fn backlight_device() -> Option<(String, u64, Option<u64>)> {
    let rd = fs::read_dir("/sys/class/backlight").ok()?;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let dir = entry.path();
        let max = fs::read_to_string(dir.join("max_brightness"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);
        if max == 0 {
            continue;
        }
        let cur = fs::read_to_string(dir.join("brightness"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok());
        return Some((name, max, cur));
    }
    None
}

fn query_brightness() -> Option<u32> {
    let (_, max, cur) = backlight_device()?;
    let cur = cur?;
    Some((((cur as f64) * 100.0 / (max as f64)).round() as u32).min(100))
}

fn read_night_mode() -> bool {
    fs::read_to_string(home_dir().join(".config/hypr/.current_shader"))
        .map(|s| s.trim().eq_ignore_ascii_case("night-warm"))
        .unwrap_or(false)
}

pub fn set_volume_percent(state: &Arc<Mutex<ShellState>>, ping: &Ping, pct: u32) {
    let pct = pct.min(150);
    let arg = format!("{:.2}", pct as f64 / 100.0);
    let _ = Command::new("/usr/bin/wpctl")
        .args(["set-volume", "-l", "1.5", "@DEFAULT_AUDIO_SINK@", &arg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let (sv, sm, srcv, srcm) = query_audio_state();
    if let Ok(mut st) = state.lock() {
        let dur = st.config.osd.duration_ms;
        st.audio.sink_volume = sv;
        st.audio.sink_muted = sm;
        st.audio.source_volume = srcv;
        st.audio.source_muted = srcm;
        if st.config.osd.enabled {
            st.osd = Some(OsdState {
                kind: "volume".into(),
                label: "Volume".into(),
                percent: sv,
                muted: sm,
                expires_at: Instant::now() + Duration::from_millis(dur),
            });
        }
        st.bump();
    }
    ping.ping();
}

pub fn set_brightness_percent(state: &Arc<Mutex<ShellState>>, ping: &Ping, pct: u32) {
    let pct = pct.min(100);
    let Some((dev, max, _)) = backlight_device() else {
        if let Ok(mut st) = state.lock() {
            st.brightness_available = false;
            st.bump();
        }
        ping.ping();
        return;
    };
    let raw = ((pct as f64 / 100.0) * max as f64).round() as u64;
    let raw_s = raw.to_string();
    let _ = Command::new("/usr/bin/brightnessctl")
        .args(["-q", "-d", &dev, "set", &raw_s])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if let Ok(mut st) = state.lock() {
        let dur = st.config.osd.duration_ms;
        st.brightness_available = true;
        st.brightness_percent = pct;
        if st.config.osd.enabled {
            st.osd = Some(OsdState {
                kind: "brightness".into(),
                label: "Brilho".into(),
                percent: pct,
                muted: false,
                expires_at: Instant::now() + Duration::from_millis(dur),
            });
        }
        st.bump();
    }
    ping.ping();
}

pub fn toggle_wifi(state: &Arc<Mutex<ShellState>>, ping: &Ping) {
    let target = if let Ok(mut st) = state.lock() {
        let next = !st.wifi_enabled;
        st.wifi_enabled = next;
        st.bump();
        next
    } else {
        return;
    };
    ping.ping();
    spawn_shell_detached(&format!(
        "/usr/bin/nmcli radio wifi {}",
        if target { "on" } else { "off" }
    ));
    let state_c = Arc::clone(state);
    let ping_c = ping.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(1400));
        if let Some(actual) = query_wifi_enabled() {
            if let Ok(mut st) = state_c.lock() {
                if st.wifi_enabled != actual {
                    st.wifi_enabled = actual;
                    st.bump();
                    drop(st);
                    ping_c.ping();
                }
            }
        }
    });
}

pub fn toggle_bluetooth(state: &Arc<Mutex<ShellState>>, ping: &Ping) {
    let target = if let Ok(mut st) = state.lock() {
        if !st.bluetooth_available {
            return;
        }
        let next = !st.bluetooth_enabled;
        st.bluetooth_enabled = next;
        st.bump();
        Some(next)
    } else {
        None
    };
    let Some(enable) = target else { return };
    ping.ping();
    spawn_shell_detached(&format!(
        "/usr/bin/timeout 2 /usr/bin/bluetoothctl power {}",
        if enable { "on" } else { "off" }
    ));
    let state_c = Arc::clone(state);
    let ping_c = ping.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(1400));
        if let Some((avail, actual)) = query_bluetooth_state() {
            if let Ok(mut st) = state_c.lock() {
                if st.bluetooth_available != avail || st.bluetooth_enabled != actual {
                    st.bluetooth_available = avail;
                    st.bluetooth_enabled = actual;
                    st.bump();
                    drop(st);
                    ping_c.ping();
                }
            }
        }
    });
}

pub fn toggle_night_mode(state: &Arc<Mutex<ShellState>>, ping: &Ping) {
    if let Ok(mut st) = state.lock() {
        st.night_mode = !st.night_mode;
        st.bump();
    }
    ping.ping();
    spawn_shell_detached(&format!(
        "{}/dotfiles/scripts/soberano-theme-rs shader toggle-night",
        home_dir().display()
    ));
    let state_c = Arc::clone(state);
    let ping_c = ping.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(1400));
        let actual = read_night_mode();
        if let Ok(mut st) = state_c.lock() {
            if st.night_mode != actual {
                st.night_mode = actual;
                st.bump();
                drop(st);
                ping_c.ping();
            }
        }
    });
}

fn weather_code_label(code: i64) -> &'static str {
    match code {
        0 => "Limpo",
        1 => "Quase limpo",
        2 => "Parcial. nublado",
        3 => "Nublado",
        45 | 48 => "Névoa",
        51 | 53 | 55 | 56 | 57 => "Garoa",
        61 | 63 | 65 | 66 | 67 => "Chuva",
        71 | 73 | 75 | 77 => "Neve",
        80 | 81 | 82 => "Pancadas",
        85 | 86 => "Neve",
        95 | 96 | 99 => "Tempestade",
        _ => "",
    }
}

pub fn spawn_system_poller(state: Arc<Mutex<ShellState>>, ping: Ping) {
    thread::spawn(move || {
        let mut prev_cpu = read_cpu_ticks();
        let mut prev_net = read_net_bytes();
        let mut prev_time = Instant::now();
        let mut tick = 0u64;

        loop {
            let now = Instant::now();
            let dt = now.duration_since(prev_time).as_secs_f64().max(0.5);
            prev_time = now;

            let mut cpu_pct = None;
            if let (Some((pi, pt)), Some((ci, ct))) = (prev_cpu, read_cpu_ticks()) {
                let dtot = ct.saturating_sub(pt);
                let didle = ci.saturating_sub(pi);
                if dtot > 0 {
                    cpu_pct = Some((((dtot.saturating_sub(didle)) * 100) / dtot).min(100) as u8);
                }
                prev_cpu = Some((ci, ct));
            } else {
                prev_cpu = read_cpu_ticks();
            }

            let mem = read_meminfo();
            let (rx, tx, primary_iface) = read_net_bytes();
            let down_bps = ((rx.saturating_sub(prev_net.0)) as f64 / dt) as u64;
            let up_bps = ((tx.saturating_sub(prev_net.1)) as f64 / dt) as u64;
            prev_net = (rx, tx, primary_iface.clone());

            let mount = state
                .lock()
                .map(|s| s.config.storage_mount.clone())
                .unwrap_or_else(|_| "/".into());
            let storage_pct = if tick % 10 == 0 {
                Some(read_storage_percent(&mount))
            } else {
                None
            };
            let batt = if tick % 5 == 0 { Some(read_battery()) } else { None };
            let audio = if tick % 2 == 0 { Some(query_audio_state()) } else { None };
            let net_fb = if tick % 4 == 0 {
                Some(read_sys_network_fallback(&primary_iface))
            } else {
                None
            };
            let wifi_state = if tick % 5 == 0 { query_wifi_enabled() } else { None };
            let bt_state = if tick % 5 == 0 { query_bluetooth_state() } else { None };
            let brightness_state = if tick % 5 == 0 {
                Some(query_brightness())
            } else {
                None
            };
            let night_state = if tick % 5 == 0 {
                Some(read_night_mode())
            } else {
                None
            };

            let mut changed = false;
            if let Ok(mut st) = state.lock() {
                let prev_cpu_pct = st.cpu_percent;
                let prev_ram_pct = st.ram_percent;
                let prev_stor = st.storage_percent;
                let prev_dn = st.net_down_bps / 1024;
                let prev_up = st.net_up_bps / 1024;
                let prev_batt = st.battery.clone();
                let prev_audio = st.audio.clone();
                let prev_net_st = st.network.clone();
                let prev_wifi = st.wifi_enabled;
                let prev_bt = (st.bluetooth_available, st.bluetooth_enabled);
                let prev_bri = (st.brightness_available, st.brightness_percent);
                let prev_night = st.night_mode;

                if let Some(c) = cpu_pct {
                    st.cpu_percent = c;
                }
                if let Some((pct, used, tot)) = mem {
                    st.ram_percent = pct;
                    st.ram_used_gb = used;
                    st.ram_total_gb = tot;
                }
                if let Some(sp) = storage_pct {
                    st.storage_percent = sp;
                }
                st.net_down_bps = down_bps;
                st.net_up_bps = up_bps;
                if let Some((present, pct, charging)) = batt {
                    st.battery.present = present;
                    st.battery.percent = pct;
                    st.battery.charging = charging;
                }
                if let Some((sv, sm, srcv, srcm)) = audio {
                    st.audio.sink_volume = sv;
                    st.audio.sink_muted = sm;
                    st.audio.source_volume = srcv;
                    st.audio.source_muted = srcm;
                }
                if let Some((kind, iface, ip)) = net_fb {
                    if st.network.ssid.is_empty() || kind == "offline" || kind == "wired" {
                        st.network.kind = kind;
                    }
                    if !iface.is_empty() {
                        st.network.iface = iface;
                    }
                    if !ip.is_empty() {
                        st.network.ip = ip;
                    }
                }
                if let Some(w) = wifi_state {
                    st.wifi_enabled = w;
                }
                if let Some((avail, en)) = bt_state {
                    st.bluetooth_available = avail;
                    st.bluetooth_enabled = if avail { en } else { false };
                }
                if let Some(b) = brightness_state {
                    match b {
                        Some(pct) => {
                            st.brightness_available = true;
                            st.brightness_percent = pct;
                        }
                        None => {
                            st.brightness_available = false;
                        }
                    }
                }
                if let Some(n) = night_state {
                    st.night_mode = n;
                }
                changed = st.cpu_percent != prev_cpu_pct
                    || st.ram_percent != prev_ram_pct
                    || st.storage_percent != prev_stor
                    || (st.net_down_bps / 1024) != prev_dn
                    || (st.net_up_bps / 1024) != prev_up
                    || st.battery != prev_batt
                    || st.audio != prev_audio
                    || st.network != prev_net_st
                    || st.wifi_enabled != prev_wifi
                    || (st.bluetooth_available, st.bluetooth_enabled) != prev_bt
                    || (st.brightness_available, st.brightness_percent) != prev_bri
                    || st.night_mode != prev_night;
                if changed {
                    st.bump();
                }
            }
            if changed {
                ping.ping();
            }
            tick = tick.wrapping_add(1);
            thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Async weather poller (Open-Meteo, zero blocking, 0 extra TLS crates).
pub fn spawn_weather_poller(state: Arc<Mutex<ShellState>>, ping: Ping) {
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(3));
        loop {
            let (loc, refresh_s) = state
                .lock()
                .map(|s| (s.config.weather_location.clone(), s.config.weather_refresh_secs))
                .unwrap_or_else(|_| ("Sao Paulo".into(), 1800));
            if !loc.trim().is_empty() {
                let encoded = loc.replace(' ', "%20");
                let geo_url = format!(
                    "https://geocoding-api.open-meteo.com/v1/search?name={encoded}&count=1&format=json"
                );
                if let Ok(out) = Command::new("/usr/bin/curl")
                    .args(["-fsS", "--max-time", "6", &geo_url])
                    .stdin(Stdio::null())
                    .output()
                {
                    if out.status.success() {
                        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                            if let Some(first) = v.get("results").and_then(|r| r.get(0)) {
                                if let (Some(lat), Some(lon)) = (
                                    first.get("latitude").and_then(|x| x.as_f64()),
                                    first.get("longitude").and_then(|x| x.as_f64()),
                                ) {
                                    let w_url = format!(
                                        "https://api.open-meteo.com/v1/forecast?latitude={lat:.3}&longitude={lon:.3}&current=temperature_2m,weather_code"
                                    );
                                    if let Ok(wout) = Command::new("/usr/bin/curl")
                                        .args(["-fsS", "--max-time", "6", &w_url])
                                        .stdin(Stdio::null())
                                        .output()
                                    {
                                        if wout.status.success() {
                                            if let Ok(wv) = serde_json::from_slice::<serde_json::Value>(&wout.stdout) {
                                                if let Some(temp) = wv
                                                    .get("current")
                                                    .and_then(|c| c.get("temperature_2m"))
                                                    .and_then(|t| t.as_f64())
                                                {
                                                    let code = wv
                                                        .get("current")
                                                        .and_then(|c| c.get("weather_code"))
                                                        .and_then(|c| c.as_i64())
                                                        .unwrap_or(-1);
                                                    if let Ok(mut st) = state.lock() {
                                                        st.weather_temp = format!("{}°C", temp.round() as i32);
                                                        st.weather_desc = weather_code_label(code).to_string();
                                                        st.bump();
                                                    }
                                                    ping.ping();
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            thread::sleep(Duration::from_secs(refresh_s.max(600)));
        }
    });
}

pub fn parse_custom_line(raw: &str) -> CustomOutput {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
            return CustomOutput {
                text: v.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                tooltip: v.get("tooltip").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                class: v.get("class").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            };
        }
    }
    CustomOutput {
        text: trimmed.to_string(),
        tooltip: String::new(),
        class: String::new(),
    }
}

/// Spawns poll and watch workers ONLY for custom modules actually referenced in the active layout.
pub fn spawn_custom_workers(state: Arc<Mutex<ShellState>>, ping: Ping) {
    thread::spawn(move || {
        let mut active_watchers: HashMap<String, Child> = HashMap::new();
        let mut last_poll: HashMap<String, Instant> = HashMap::new();

        loop {
            let (wanted, all_customs): (Vec<String>, BTreeMap<String, CustomModuleCfg>) = {
                let Ok(st) = state.lock() else {
                    thread::sleep(Duration::from_secs(1));
                    continue;
                };
                let mut ids = Vec::new();
                fn collect(entries: &[crate::config::LayoutEntry], out: &mut Vec<String>) {
                    for e in entries {
                        match e {
                            crate::config::LayoutEntry::Module { id, .. } => {
                                if id.starts_with("custom-") && !out.contains(id) {
                                    out.push(id.clone());
                                }
                            }
                            crate::config::LayoutEntry::Group { modules, .. } => {
                                collect(modules, out);
                            }
                        }
                    }
                }
                for lay in &st.config.layouts {
                    if lay.show {
                        collect(&lay.left, &mut ids);
                        collect(&lay.center, &mut ids);
                        collect(&lay.right, &mut ids);
                    }
                }
                (ids, st.config.custom_modules.clone())
            };

            // Stop watch children no longer in the active layout
            active_watchers.retain(|k, child| {
                if !wanted.contains(k) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
                match child.try_wait() {
                    Ok(Some(_)) => false,
                    _ => true,
                }
            });

            let now = Instant::now();
            for key in &wanted {
                let Some(cm) = all_customs.get(key) else {
                    continue;
                };
                if cm.command.trim().is_empty() {
                    continue;
                }
                let expanded = cm.command.replace("$HOME", &home_dir().to_string_lossy());
                if cm.mode == "watch" {
                    if !active_watchers.contains_key(key) {
                        if let Ok(mut child) = Command::new("/usr/bin/bash")
                            .args(["-c", &expanded])
                            .stdin(Stdio::null())
                            .stdout(Stdio::piped())
                            .stderr(Stdio::null())
                            .spawn()
                        {
                            if let Some(stdout) = child.stdout.take() {
                                let k_clone = key.clone();
                                let st_clone = Arc::clone(&state);
                                let p_clone = ping.clone();
                                thread::spawn(move || {
                                    let reader = BufReader::new(stdout);
                                    for line in reader.lines() {
                                        let Ok(l) = line else { break };
                                        let parsed = parse_custom_line(&l);
                                        let mut changed = false;
                                        if let Ok(mut st) = st_clone.lock() {
                                            if st.custom.get(&k_clone) != Some(&parsed) {
                                                st.custom.insert(k_clone.clone(), parsed);
                                                st.bump();
                                                changed = true;
                                            }
                                        }
                                        if changed {
                                            p_clone.ping();
                                        }
                                    }
                                });
                            }
                            active_watchers.insert(key.clone(), child);
                        }
                    }
                } else {
                    let due = last_poll
                        .get(key)
                        .map(|t| now.duration_since(*t).as_millis() >= cm.interval_ms as u128)
                        .unwrap_or(true);
                    if due {
                        last_poll.insert(key.clone(), now);
                        let k_clone = key.clone();
                        let st_clone = Arc::clone(&state);
                        let p_clone = ping.clone();
                        thread::spawn(move || {
                            if let Ok(out) = Command::new("/usr/bin/bash")
                                .args(["-c", &expanded])
                                .stdin(Stdio::null())
                                .output()
                            {
                                let line = String::from_utf8_lossy(&out.stdout)
                                    .lines()
                                    .next()
                                    .unwrap_or("")
                                    .to_string();
                                let parsed = parse_custom_line(&line);
                                let mut changed = false;
                                if let Ok(mut st) = st_clone.lock() {
                                    if st.custom.get(&k_clone) != Some(&parsed) {
                                        st.custom.insert(k_clone, parsed);
                                        st.bump();
                                        changed = true;
                                    }
                                }
                                if changed {
                                    p_clone.ping();
                                }
                            }
                        });
                    }
                }
            }

            thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Optional CAVA live bars streamer (runs ONLY when `cava` is in the active bar layout).
pub fn spawn_cava_worker(state: Arc<Mutex<ShellState>>, ping: Ping) {
    thread::spawn(move || {
        let mut child_opt: Option<Child> = None;
        loop {
            let (needs_cava, bar_count) = state
                .lock()
                .map(|s| {
                    let has = s.config.layouts.iter().any(|l| {
                        l.show
                            && [&l.left, &l.center, &l.right].iter().any(|sec| {
                                sec.iter().any(|e| match e {
                                    crate::config::LayoutEntry::Module { id, .. } => id == "cava",
                                    crate::config::LayoutEntry::Group { modules, .. } => {
                                        modules.iter().any(|m| matches!(m, crate::config::LayoutEntry::Module { id, .. } if id == "cava"))
                                    }
                                })
                            })
                    });
                    (has, s.config.cava_bars.clamp(4, 24))
                })
                .unwrap_or((false, 12));

            if !needs_cava {
                if let Some(mut ch) = child_opt.take() {
                    let _ = ch.kill();
                    let _ = ch.wait();
                }
                thread::sleep(Duration::from_secs(3));
                continue;
            }

            if child_opt.is_none() && std::path::Path::new("/usr/bin/cava").is_file() {
                let cfg_path = runtime_dir().join("soberano-bar-cava.conf");
                let cfg_txt = format!(
                    "[general]\nframerate = 30\nbars = {bar_count}\n[output]\nmethod = raw\nraw_target = /dev/stdout\ndata_format = ascii\nascii_max_range = 100\n"
                );
                if fs::write(&cfg_path, cfg_txt).is_ok() {
                    if let Ok(mut ch) = Command::new("/usr/bin/cava")
                        .args(["-p", &cfg_path.to_string_lossy()])
                        .stdin(Stdio::null())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .spawn()
                    {
                        if let Some(stdout) = ch.stdout.take() {
                            let st_c = Arc::clone(&state);
                            let p_c = ping.clone();
                            thread::spawn(move || {
                                let reader = BufReader::new(stdout);
                                let mut last_nonzero = true;
                                for line in reader.lines() {
                                    let Ok(l) = line else { break };
                                    let vals: Vec<f64> = l
                                        .split(';')
                                        .filter(|s| !s.is_empty())
                                        .filter_map(|s| s.parse::<f64>().ok())
                                        .map(|v| (v / 100.0).clamp(0.0, 1.0))
                                        .collect();
                                    if vals.is_empty() {
                                        continue;
                                    }
                                    let nonzero = vals.iter().any(|&v| v > 0.02);
                                    if !nonzero && !last_nonzero {
                                        continue;
                                    }
                                    last_nonzero = nonzero;
                                    if let Ok(mut st) = st_c.lock() {
                                        st.cava_bars = vals;
                                        st.bump();
                                    }
                                    p_c.ping();
                                }
                            });
                        }
                        child_opt = Some(ch);
                    }
                }
            }
            if let Some(ref mut ch) = child_opt {
                if matches!(ch.try_wait(), Ok(Some(_))) {
                    child_opt = None;
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Zero-polling Linux `inotify` watcher for instant live reload of config, styles, and Matugen palette.
pub fn spawn_config_watcher(state: Arc<Mutex<ShellState>>, ping: Ping) {
    thread::spawn(move || {
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
        if fd < 0 {
            return;
        }
        let mut watch_dirs = vec![
            config_dir().join("wayle"),
            config_dir().join("wayle/styles"),
            cache_dir().join("wayle"),
            home_dir().join("dotfiles/config/wayle"),
            home_dir().join("dotfiles/config/wayle/styles"),
        ];
        if let Some(p) = wayle_config_path().parent() {
            watch_dirs.push(p.to_path_buf());
        }
        let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_CREATE | libc::IN_ATTRIB;
        for d in watch_dirs {
            if let Ok(cs) = CString::new(d.to_string_lossy().as_ref()) {
                unsafe {
                    libc::inotify_add_watch(fd, cs.as_ptr(), mask);
                }
            }
        }
        let mut buf = [0u8; 4096];
        loop {
            let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
            if n <= 0 {
                thread::sleep(Duration::from_millis(300));
                continue;
            }
            // Trailing-edge debounce so theme switches writing multiple files coalesce into 1 redraw
            thread::sleep(Duration::from_millis(35));
            let new_cfg = load_live_config();
            if let Ok(mut st) = state.lock() {
                st.config = new_cfg;
                st.config_dirty = true;
                st.bump();
            }
            ping.ping();
        }
    });
}

/// Control UNIX socket (`$XDG_RUNTIME_DIR/soberano-bar.sock`) for zero-restart reload, OSD, and popup triggers.
pub fn spawn_control_socket(state: Arc<Mutex<ShellState>>, ping: Ping, dbus_tx: DbusHandle) {
    thread::spawn(move || {
        let path = control_socket_path();
        let _ = fs::remove_file(&path);
        let Ok(listener) = UnixListener::bind(&path) else {
            return;
        };
        for stream in listener.incoming().flatten() {
            let Ok(mut writer) = stream.try_clone() else {
                continue;
            };
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            let Some(&cmd) = parts.first() else { continue };
            match cmd {
                "status" => {
                    let reply = if let Ok(st) = state.lock() {
                        let items: Vec<String> = st
                            .tray_items
                            .iter()
                            .map(|i| {
                                let px = i
                                    .pixmap
                                    .as_ref()
                                    .map(|p| format!("{}x{}", p.width, p.height))
                                    .unwrap_or_else(|| "none".into());
                                format!(
                                    "{}(icon='{}',px={},menu='{}',is_menu={})",
                                    i.title, i.icon_name, px, i.menu_path, i.item_is_menu
                                )
                            })
                            .collect();
                        let popup_desc = match &st.popup {
                            ActivePopup::None => "None".to_string(),
                            ActivePopup::Calendar { year, month } => format!("Calendar({year}-{month:02})"),
                            ActivePopup::Notifications => "Notifications".to_string(),
                            ActivePopup::Media => "Media".to_string(),
                            ActivePopup::Network => "Network".to_string(),
                            ActivePopup::ControlCenter => "ControlCenter".to_string(),
                            ActivePopup::TrayMenu { submenu_id, .. } => format!(
                                "TrayMenu(entries={},sub={:?})",
                                st.tray_menu_entries.len(),
                                submenu_id
                            ),
                        };
                        format!(
                            "tray={} [{}] | ws={} | dna={:?} | popup={}\n",
                            items.len(),
                            items.join("; "),
                            st.focused_workspace,
                            st.config.theme_dna,
                            popup_desc
                        )
                    } else {
                        "locked\n".to_string()
                    };
                    let _ = writer.write_all(reply.as_bytes());
                }
                "tray-menu" => {
                    let idx: usize = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
                    let key_opt = state
                        .lock()
                        .ok()
                        .and_then(|st| st.tray_items.get(idx).map(|i| i.key.clone()));
                    if let Some(key) = key_opt {
                        dbus_tx.send(DbusCmd::TrayFetchMenu {
                            key,
                            x: 1650,
                            mon: String::new(),
                        });
                        let _ = writer.write_all(b"ok\n");
                    } else {
                        let _ = writer.write_all(b"no-item\n");
                    }
                }
                "close-popup" => {
                    if let Ok(mut st) = state.lock() {
                        st.popup = ActivePopup::None;
                        st.hover_popup_action = None;
                        st.bump();
                    }
                    ping.ping();
                    let _ = writer.write_all(b"ok\n");
                }
                "reload" => {
                    let new_cfg = load_live_config();
                    if let Ok(mut st) = state.lock() {
                        st.config = new_cfg;
                        st.config_dirty = true;
                        st.bump();
                    }
                    ping.ping();
                }
                "osd" => {
                    let kind = parts.get(1).copied().unwrap_or("volume");
                    let pct: u32 = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(50);
                    let muted = parts.get(3).map(|s| *s == "1" || *s == "true" || *s == "muted").unwrap_or(false);
                    if let Ok(mut st) = state.lock() {
                        let dur = st.config.osd.duration_ms;
                        if kind == "volume" {
                            st.audio.sink_volume = pct;
                            st.audio.sink_muted = muted;
                        } else if kind == "mic" {
                            st.audio.source_volume = pct;
                            st.audio.source_muted = muted;
                        }
                        if st.config.osd.enabled {
                            st.osd = Some(OsdState {
                                kind: kind.to_string(),
                                label: kind.to_string(),
                                percent: pct,
                                muted,
                                expires_at: Instant::now() + Duration::from_millis(dur),
                            });
                        }
                        st.bump();
                    }
                    ping.ping();
                }
                "toggle-notifications" => {
                    if let Ok(mut st) = state.lock() {
                        st.popup = if st.popup == ActivePopup::Notifications {
                            ActivePopup::None
                        } else {
                            for n in &mut st.notifications {
                                n.read = true;
                            }
                            ActivePopup::Notifications
                        };
                        st.bump();
                    }
                    ping.ping();
                }
                "toggle-calendar" => {
                    if let Ok(mut st) = state.lock() {
                        let now = Local::now();
                        st.popup = if matches!(st.popup, ActivePopup::Calendar { .. }) {
                            ActivePopup::None
                        } else {
                            ActivePopup::Calendar {
                                year: now.year(),
                                month: now.month(),
                            }
                        };
                        st.bump();
                    }
                    ping.ping();
                }
                "dnd" => {
                    if let Ok(mut st) = state.lock() {
                        st.dnd = !st.dnd;
                        st.bump();
                    }
                    ping.ping();
                }
                "toggle-control-center" | "control-center" => {
                    if let Ok(mut st) = state.lock() {
                        st.popup = if st.popup == ActivePopup::ControlCenter {
                            ActivePopup::None
                        } else {
                            st.popup_anchor_x = 0;
                            st.popup_monitor.clear();
                            ActivePopup::ControlCenter
                        };
                        st.hover_popup_action = None;
                        st.bump();
                    }
                    ping.ping();
                    let _ = writer.write_all(b"ok\n");
                }
                _ => {}
            }
        }
    });
}

/// Sends a one-shot command to a running `soberano-bar-rs` instance and returns any reply.
pub fn send_control_command(msg: &str) -> Result<String, String> {
    let path = control_socket_path();
    let mut stream = UnixStream::connect(&path)
        .map_err(|e| format!("soberano-bar-rs não está ativo em {}: {e}", path.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    stream
        .write_all(format!("{msg}\n").as_bytes())
        .map_err(|e| format!("Falha ao enviar comando: {e}"))?;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_and_custom_json() {
        assert_eq!(parse_wpctl_volume("Volume: 0.72"), Some((72, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.45 [MUTED]"), Some((45, true)));
        let c = parse_custom_line(r#"{"text":"3","tooltip":"3 updates","class":"has-updates"}"#);
        assert_eq!(c.text, "3");
        assert_eq!(c.tooltip, "3 updates");
        assert_eq!(c.class, "has-updates");
        let plain = parse_custom_line("  42°C  ");
        assert_eq!(plain.text, "42°C");
    }
}
