//! Live system telemetry (/proc, sysfs hwmon/DRM, nvidia-smi, PipeWire wpctl)
//! and native Soberano service integration (power, audio, sounds, themes).

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default)]
pub struct TelemetrySnapshot {
    pub clock_hhmm: String,
    pub cpu_pct: u8,
    pub ram_used_gib: f32,
    pub ram_total_gib: f32,
    pub gpu_temp_c: Option<u32>,
    pub gpu_util_pct: Option<u8>,
    pub power_profile: String,
    pub volume_pct: u8,
    pub muted: bool,
}

#[derive(Clone, Copy, Default)]
struct CpuPrev {
    total: u64,
    idle: u64,
}

static CPU_PREV: Mutex<CpuPrev> = Mutex::new(CpuPrev { total: 0, idle: 0 });
static LAST_SFX: Mutex<Option<Instant>> = Mutex::new(None);

pub fn read_telemetry() -> TelemetrySnapshot {
    let clock_hhmm = read_local_clock();
    let cpu_pct = read_cpu_pct();
    let (ram_used_gib, ram_total_gib) = read_ram_gib();
    let (gpu_temp_c, gpu_util_pct) = read_gpu_stats();
    let power_profile = read_power_profile();
    let (volume_pct, muted) = read_pipewire_volume();

    TelemetrySnapshot {
        clock_hhmm,
        cpu_pct,
        ram_used_gib,
        ram_total_gib,
        gpu_temp_c,
        gpu_util_pct,
        power_profile,
        volume_pct,
        muted,
    }
}

/// Plays a native Soberano UI sound asynchronously with debounce so rapid
/// D-pad movement feels crisp without spawning storms.
pub fn play_ui_sound(event: &str, enabled: bool) {
    if !enabled {
        return;
    }
    if let Ok(mut guard) = LAST_SFX.lock() {
        if let Some(prev) = *guard {
            if prev.elapsed() < Duration::from_millis(75) {
                return;
            }
        }
        *guard = Some(Instant::now());
    }
    let Some(bin) = resolve_soberano_script("soberano-soundd-rs") else {
        return;
    };
    let _ = Command::new(bin)
        .args(["--play", event])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Plays the active Soberano theme's native DSP boot chime asynchronously.
pub fn play_boot_sound(enabled: bool) {
    if !enabled {
        return;
    }
    let Some(bin) = resolve_soberano_script("soberano-soundd-rs") else {
        return;
    };
    let _ = Command::new(bin)
        .arg("--boot")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn current_user_display() -> String {
    env::var("USER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Soberano".to_string())
}

pub fn set_power_profile(flag: &str) -> Result<String, String> {
    if let Some(bin) = resolve_soberano_script("soberano-power-rs") {
        Command::new(bin)
            .arg(flag)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Falha ao aplicar perfil {flag}: {e}"))?;
        return Ok(format!("Perfil {flag} acionado."));
    }
    Err("soberano-power-rs não encontrado.".into())
}

pub fn set_volume_pct(pct: u8) {
    let clamped = pct.min(150);
    let arg = format!("{clamped}%");
    let _ = Command::new("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &arg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn toggle_mute() {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn open_audio_manager() {
    if let Some(bin) = resolve_soberano_script("soberano-audiod-rs") {
        let _ = Command::new(bin)
            .arg("gui")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        let _ = Command::new("pavucontrol")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

pub fn open_theme_manager() {
    if let Some(bin) = resolve_soberano_script("soberano-theme-rs") {
        let _ = Command::new(bin)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

pub fn run_power_action(action: &str) {
    match action {
        "reboot" => {
            let _ = Command::new("systemctl").arg("reboot").spawn();
        }
        "poweroff" => {
            let _ = Command::new("systemctl").arg("poweroff").spawn();
        }
        "suspend" => {
            let _ = Command::new("systemctl").arg("suspend").spawn();
        }
        "hibernate" => {
            if let Some(bin) = resolve_soberano_script("soberano-power-rs") {
                let _ = Command::new(bin).arg("--hibernate").spawn();
            } else {
                let _ = Command::new("systemctl").arg("hibernate").spawn();
            }
        }
        _ => {}
    }
}

pub fn resolve_soberano_script(name: &str) -> Option<PathBuf> {
    let home = env::var("HOME").ok()?;
    let candidates = [
        PathBuf::from(&home).join("dotfiles/scripts").join(name),
        PathBuf::from(&home).join(".local/bin").join(name),
        PathBuf::from("/usr/local/bin").join(name),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    None
}

fn read_local_clock() -> String {
    unsafe {
        let mut t: libc::time_t = 0;
        libc::time(&mut t);
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

fn read_cpu_pct() -> u8 {
    let Ok(stat) = fs::read_to_string("/proc/stat") else {
        return 0;
    };
    let Some(line) = stat.lines().next() else {
        return 0;
    };
    let nums: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if nums.len() < 4 {
        return 0;
    }
    let idle = nums[3].saturating_add(*nums.get(4).unwrap_or(&0));
    let total: u64 = nums.iter().sum();

    let Ok(mut prev) = CPU_PREV.lock() else {
        return 0;
    };
    let dt = total.saturating_sub(prev.total);
    let di = idle.saturating_sub(prev.idle);
    prev.total = total;
    prev.idle = idle;
    if dt == 0 {
        return 0;
    }
    (((dt.saturating_sub(di)) * 100) / dt).min(100) as u8
}

fn read_ram_gib() -> (f32, f32) {
    let Ok(raw) = fs::read_to_string("/proc/meminfo") else {
        return (0.0, 0.0);
    };
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    for line in raw.lines() {
        if let Some(v) = line.strip_prefix("MemTotal:") {
            total_kb = v
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("MemAvailable:") {
            avail_kb = v
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        }
    }
    let used_kb = total_kb.saturating_sub(avail_kb);
    let div = 1024.0 * 1024.0;
    (used_kb as f32 / div, total_kb as f32 / div)
}

fn read_gpu_stats() -> (Option<u32>, Option<u8>) {
    // 1. Try sysfs DRM first (zero-fork instant for AMD/Intel)
    if let Ok(rd) = fs::read_dir("/sys/class/drm") {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let dev = ent.path().join("device");
            let busy = fs::read_to_string(dev.join("gpu_busy_percent"))
                .ok()
                .and_then(|s| s.trim().parse::<u8>().ok());
            let mut temp = None;
            if let Ok(hw) = fs::read_dir(dev.join("hwmon")) {
                for h in hw.flatten() {
                    if let Ok(t) = fs::read_to_string(h.path().join("temp1_input")) {
                        if let Ok(mc) = t.trim().parse::<u32>() {
                            temp = Some(mc / 1000);
                            break;
                        }
                    }
                }
            }
            if busy.is_some() || temp.is_some() {
                return (temp, busy);
            }
        }
    }

    // 2. Fallback to nvidia-smi (fast single query)
    if let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=temperature.gpu,utilization.gpu",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            return parse_nvidia_smi_csv(&txt);
        }
    }

    (None, None)
}

fn parse_nvidia_smi_csv(txt: &str) -> (Option<u32>, Option<u8>) {
    let Some(first) = txt.lines().next() else {
        return (None, None);
    };
    let parts: Vec<&str> = first.split(',').map(str::trim).collect();
    let temp = parts
        .first()
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| v.round().clamp(0.0, 150.0) as u32);
    let util = parts
        .get(1)
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| v.round().clamp(0.0, 100.0) as u8);
    (temp, util)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_float_and_int_nvidia_smi_output() {
        assert_eq!(parse_nvidia_smi_csv("32.56, 6\n"), (Some(33), Some(6)));
        assert_eq!(parse_nvidia_smi_csv("58, 94\n"), (Some(58), Some(94)));
        assert_eq!(parse_nvidia_smi_csv(""), (None, None));
    }
}

fn read_power_profile() -> String {
    if let Some(bin) = resolve_soberano_script("soberano-power-rs") {
        if let Ok(out) = Command::new(bin).arg("--status").output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return s;
                }
            }
        }
    }
    "balanced".into()
}

fn read_pipewire_volume() -> (u8, bool) {
    let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
    else {
        return (50, false);
    };
    if !out.status.success() {
        return (50, false);
    }
    let txt = String::from_utf8_lossy(&out.stdout);
    let muted = txt.contains("[MUTED]");
    let pct = txt
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<f32>().ok())
        .map(|v| (v * 100.0).round().clamp(0.0, 150.0) as u8)
        .unwrap_or(50);
    (pct, muted)
}
