use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const DMA_LATENCY_DEV: &str = "/dev/cpu_dma_latency";
const DMA_LATENCY_PID_FILE: &str = "/run/soberano-dma-latency.pid";

extern "C" {
    fn geteuid() -> u32;
    fn fork() -> i32;
    fn setsid() -> i32;
    fn dup2(oldfd: i32, newfd: i32) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
    fn _exit(status: i32) -> !;
}

fn is_root() -> bool {
    // SAFETY: infallible POSIX syscall.
    unsafe { geteuid() == 0 }
}

fn nvidia_smi_bin() -> &'static str {
    if Path::new("/usr/bin/nvidia-smi").is_file() {
        "/usr/bin/nvidia-smi"
    } else if !is_root() {
        "nvidia-smi"
    } else {
        "/usr/bin/nvidia-smi"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GovMode {
    Eco,
    Balanced,
    Compute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HwAction {
    Eco,
    Balanced,
    Compute,
    GameOn,
    GameOffEco,
    GameOffBalanced,
}

impl HwAction {
    pub fn parse_strict(s: &str) -> Option<Self> {
        match s {
            "eco" => Some(Self::Eco),
            "balanced" => Some(Self::Balanced),
            "compute" => Some(Self::Compute),
            "game-on" => Some(Self::GameOn),
            "game-off-eco" => Some(Self::GameOffEco),
            "game-off" | "game-off-balanced" => Some(Self::GameOffBalanced),
            _ => None,
        }
    }

    pub fn as_arg(self) -> &'static str {
        match self {
            Self::Eco => "eco",
            Self::Balanced => "balanced",
            Self::Compute => "compute",
            Self::GameOn => "game-on",
            Self::GameOffEco => "game-off-eco",
            Self::GameOffBalanced => "game-off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoostKind {
    Boost,
    NoTurbo,
    None,
}

impl BoostKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Boost => "boost",
            Self::NoTurbo => "no_turbo",
            Self::None => "none",
        }
    }
}

fn read_trimmed(path: &Path) -> String {
    fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn cpu_name() -> String {
    if let Ok(content) = fs::read_to_string("/proc/cpuinfo") {
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("model name") {
                if let Some((_, val)) = rest.split_once(':') {
                    let cleaned = sanitize_cpu_name(val);
                    if !cleaned.is_empty() {
                        return cleaned;
                    }
                }
            }
        }
    }
    if let Ok(out) = Command::new("lscpu").output() {
        let s = String::from_utf8_lossy(&out.stdout);
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("Model name:") {
                let cleaned = sanitize_cpu_name(rest);
                if !cleaned.is_empty() {
                    return cleaned;
                }
            }
        }
    }
    "CPU".to_string()
}

pub fn sanitize_cpu_name(raw: &str) -> String {
    let stripped = raw
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("(tm)", "")
        .replace("(r)", "");
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn cpu_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

pub fn cpu_driver() -> String {
    if !is_root() {
        if let Ok(v) = std::env::var("SOB_FAKE_DRIVER") {
            if !v.is_empty() {
                return v;
            }
        }
    }
    read_trimmed(Path::new("/sys/devices/system/cpu/cpu0/cpufreq/scaling_driver"))
}

pub fn cpu_governors() -> Vec<String> {
    if !is_root() {
        if let Ok(v) = std::env::var("SOB_FAKE_GOVS") {
            if !v.is_empty() {
                return v.split_whitespace().map(str::to_string).collect();
            }
        }
    }
    read_trimmed(Path::new(
        "/sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors",
    ))
    .split_whitespace()
    .map(str::to_string)
    .collect()
}

/// Pure policy resolver:
/// On `*pstate*`, `"powersave"` means dynamic scaling (EPP carries the bias).
/// On `acpi-cpufreq` / `intel_cpufreq`, `"powersave"` pins CPU to its floor,
/// so Balanced never picks it.
pub fn pick_governor_from(mode: GovMode, driver: &str, govs: &[String]) -> Option<String> {
    if govs.is_empty() {
        return None;
    }
    let has = |want: &str| govs.iter().any(|g| g == want);

    if driver.contains("pstate") {
        if mode == GovMode::Compute && has("performance") {
            return Some("performance".to_string());
        }
        if has("powersave") {
            return Some("powersave".to_string());
        }
    }

    match mode {
        GovMode::Compute => {
            for g in ["performance", "conservative"] {
                if has(g) {
                    return Some(g.to_string());
                }
            }
        }
        GovMode::Eco => {
            for g in ["powersave", "conservative"] {
                if has(g) {
                    return Some(g.to_string());
                }
            }
        }
        GovMode::Balanced => {
            for g in ["schedutil", "ondemand", "conservative", "performance"] {
                if has(g) {
                    return Some(g.to_string());
                }
            }
        }
    }
    None
}

pub fn pick_governor(mode: GovMode) -> Option<String> {
    pick_governor_from(mode, &cpu_driver(), &cpu_governors())
}

pub fn epp_supported() -> bool {
    Path::new("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference").exists()
}

pub fn boost_kind() -> BoostKind {
    if Path::new("/sys/devices/system/cpu/cpufreq/boost").exists() {
        BoostKind::Boost
    } else if Path::new("/sys/devices/system/cpu/intel_pstate/no_turbo").exists() {
        BoostKind::NoTurbo
    } else {
        BoostKind::None
    }
}

fn cpufreq_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Ok(rd) = fs::read_dir("/sys/devices/system/cpu") else {
        return dirs;
    };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if let Some(num) = s.strip_prefix("cpu") {
            if !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()) {
                let cf = entry.path().join("cpufreq");
                if cf.is_dir() {
                    dirs.push(cf);
                }
            }
        }
    }
    dirs.sort();
    dirs
}

pub fn cpu_freq_bounds_ghz() -> (f64, f64) {
    let mut lo: Option<u64> = None;
    let mut hi: Option<u64> = None;
    for dir in cpufreq_dirs() {
        if let Ok(v) = read_trimmed(&dir.join("cpuinfo_min_freq")).parse::<u64>() {
            lo = Some(lo.map_or(v, |cur| cur.min(v)));
        }
        if let Ok(v) = read_trimmed(&dir.join("cpuinfo_max_freq")).parse::<u64>() {
            hi = Some(hi.map_or(v, |cur| cur.max(v)));
        }
    }
    let min_khz = lo.unwrap_or(600_000) as f64;
    let max_khz = hi.unwrap_or(5_000_000) as f64;
    (min_khz / 1_000_000.0, max_khz / 1_000_000.0)
}

pub fn nv_ok() -> bool {
    Command::new(nvidia_smi_bin())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn nv_clk(which: &str) -> Option<u32> {
    let query = if which == "max" {
        "clocks.max.graphics"
    } else {
        "clocks.min.graphics"
    };
    let out = Command::new(nvidia_smi_bin())
        .args(["--query-gpu", query, "--format=csv,noheader,nounits"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let first = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>();
    first.parse::<u32>().ok()
}

pub fn nv_power_limit(which: &str) -> Option<u32> {
    let out = Command::new(nvidia_smi_bin())
        .args(["-q", "-d", "POWER"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let needle = if which == "min" {
        "Min Power Limit"
    } else {
        "Max Power Limit"
    };
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if line.contains(needle) {
            if let Some((_, rhs)) = line.split_once(':') {
                let token = rhs.split_whitespace().next().unwrap_or("");
                let whole = token.split('.').next().unwrap_or("");
                if let Ok(watts) = whole.parse::<u32>() {
                    return Some(watts);
                }
            }
        }
    }
    None
}

pub fn amd_dpm_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let Ok(rd) = fs::read_dir("/sys/class/drm") else {
        return paths;
    };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if s.starts_with("card") && !s.contains('-') {
            let p = entry.path().join("device/power_dpm_force_performance_level");
            if p.is_file() {
                paths.push(p);
            }
        }
    }
    paths.sort();
    paths
}

pub fn amd_gpu_ok() -> bool {
    !amd_dpm_paths().is_empty()
}

pub fn write_sysfs(path: &Path, val: &str, dry_run: bool) {
    if dry_run {
        eprintln!("  [dry] echo {} > {}", val, path.display());
        return;
    }
    let _ = fs::write(path, format!("{val}\n"));
}

fn set_boost(on: bool, dry_run: bool) {
    match boost_kind() {
        BoostKind::Boost => {
            write_sysfs(
                Path::new("/sys/devices/system/cpu/cpufreq/boost"),
                if on { "1" } else { "0" },
                dry_run,
            );
        }
        BoostKind::NoTurbo => {
            write_sysfs(
                Path::new("/sys/devices/system/cpu/intel_pstate/no_turbo"),
                if on { "0" } else { "1" },
                dry_run,
            );
        }
        BoostKind::None => {}
    }
}

fn set_cpu_tuning(mode: GovMode, use_floor: bool, epp: &str, dry_run: bool) {
    let gov = pick_governor(mode);
    let has_epp = epp_supported();
    for dir in cpufreq_dirs() {
        let freq_src = if use_floor {
            "cpuinfo_min_freq"
        } else {
            "cpuinfo_max_freq"
        };
        let target_freq = read_trimmed(&dir.join(freq_src));
        if !target_freq.is_empty() && target_freq.bytes().all(|b| b.is_ascii_digit()) {
            write_sysfs(&dir.join("scaling_max_freq"), &target_freq, dry_run);
        }
        if let Some(ref g) = gov {
            write_sysfs(&dir.join("scaling_governor"), g, dry_run);
        }
        if has_epp {
            write_sysfs(&dir.join("energy_performance_preference"), epp, dry_run);
        }
    }
}

fn set_amd_gpu(level: &str, dry_run: bool) {
    for p in amd_dpm_paths() {
        write_sysfs(&p, level, dry_run);
    }
}

fn set_nvidia_gpu(action: HwAction, dry_run: bool) {
    if !nv_ok() {
        return;
    }
    let smi = nvidia_smi_bin();
    match action {
        HwAction::Eco => {
            let lo = nv_clk("min").unwrap_or(210);
            let hi = 450u32.max(lo + 100);
            let pl = nv_power_limit("min").unwrap_or(100);
            run_hw_cmd(smi, &["-lgc", &format!("{lo},{hi}")], dry_run);
            run_hw_cmd(smi, &["-pl", &pl.to_string()], dry_run);
        }
        HwAction::Balanced | HwAction::Compute | HwAction::GameOffEco | HwAction::GameOffBalanced => {
            let pl = nv_power_limit("max").unwrap_or(200);
            run_hw_cmd(smi, &["-rgc"], dry_run);
            run_hw_cmd(smi, &["-pl", &pl.to_string()], dry_run);
        }
        HwAction::GameOn => {
            if let Some(max_clk) = nv_clk("max") {
                let min_clk = nv_clk("min").unwrap_or(300);
                if max_clk > 500 {
                    let lock_lo = max_clk.saturating_sub(300).max(min_clk);
                    run_hw_cmd(smi, &["-lgc", &format!("{lock_lo},{max_clk}")], dry_run);
                }
            }
        }
    }
}

fn set_acpi_platform_profile(target: &str, dry_run: bool) -> bool {
    let ap = Path::new("/sys/firmware/acpi/platform_profile");
    if !ap.exists() {
        if dry_run {
            eprintln!("  [dry] platform_profile indisponível ({})", ap.display());
        }
        return false;
    }
    let val = match target {
        "power-saver" => "low-power",
        "performance" => "performance",
        _ => "balanced",
    };
    write_sysfs(ap, val, dry_run);
    true
}

fn set_sysctl(key_path: &str, val: &str, dry_run: bool) {
    let p = Path::new(key_path);
    if p.exists() || dry_run {
        write_sysfs(p, val, dry_run);
    }
}

fn run_hw_cmd(prog: &str, args: &[&str], dry_run: bool) {
    if dry_run {
        eprintln!("  [dry] {} {}", prog, args.join(" "));
        return;
    }
    let _ = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Returns true when any laptop battery is actively discharging (protects battery life).
pub fn is_battery_discharging() -> bool {
    let Ok(rd) = fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    for ent in rd.flatten() {
        let name = ent.file_name();
        if !name.to_string_lossy().starts_with("BAT") {
            continue;
        }
        let st = read_trimmed(&ent.path().join("status"));
        if st.eq_ignore_ascii_case("Discharging") {
            return true;
        }
    }
    false
}

/// Verifies that `pid` belongs to our own `soberano-power` executable before signaling.
pub fn pid_is_soberano_power(pid: i32) -> bool {
    if pid <= 1 {
        return false;
    }
    let Ok(raw) = fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let s = String::from_utf8_lossy(&raw);
    s.contains("soberano-power")
}

fn any_gamemode_state_active() -> bool {
    let Ok(rd) = fs::read_dir("/run/user") else {
        return false;
    };
    for ent in rd.flatten() {
        if ent.path().join("hypr_gamemode.state").is_file() {
            return true;
        }
    }
    false
}

/// Releases any active `/dev/cpu_dma_latency` PM QoS holder safely (verifying PID cmdline).
pub fn release_cpu_dma_latency(dry_run: bool) {
    if dry_run {
        eprintln!("  [dry] release /dev/cpu_dma_latency holder ({DMA_LATENCY_PID_FILE})");
        return;
    }
    if let Ok(raw) = fs::read_to_string(DMA_LATENCY_PID_FILE) {
        if let Ok(pid) = raw.trim().parse::<i32>() {
            if pid_is_soberano_power(pid) {
                // SAFETY: PID verified via /proc/<pid>/cmdline; SIGTERM requests graceful exit.
                unsafe {
                    kill(pid, 15);
                }
            }
        }
    }
    let _ = fs::remove_file(DMA_LATENCY_PID_FILE);
}

/// Holds `/dev/cpu_dma_latency = 0` (blocks deep C-state wakeup jitter) strictly while
/// GameMode is active on AC/desktop. Silently no-ops on VMs, discharging laptops, or kernels
/// without `/dev/cpu_dma_latency`, and exits automatically when GameMode ends or battery discharges.
pub fn acquire_cpu_dma_latency(dry_run: bool) {
    if dry_run {
        eprintln!("  [dry] hold /dev/cpu_dma_latency = 0 us while GameMode active (AC only)");
        return;
    }
    if !Path::new(DMA_LATENCY_DEV).exists() || is_battery_discharging() {
        return;
    }
    // Avoid spawning duplicate holder if one is already live
    if let Ok(raw) = fs::read_to_string(DMA_LATENCY_PID_FILE) {
        if let Ok(pid) = raw.trim().parse::<i32>() {
            if pid_is_soberano_power(pid) {
                return;
            }
        }
    }
    let Ok(mut dev) = OpenOptions::new().write(true).open(DMA_LATENCY_DEV) else {
        return;
    };
    if dev.write_all(&0i32.to_ne_bytes()).is_err() {
        return;
    }

    // SAFETY: `soberano-power-rs --apply-hw` is strictly single-threaded; child detaches stdio
    // to /dev/null immediately so parent/sudo never blocks waiting on open pipe FDs.
    let pid = unsafe { fork() };
    if pid < 0 {
        return;
    }
    if pid > 0 {
        // Parent drops its copy of `dev` (child retains open FD keeping PM QoS active).
        let _ = fs::write(DMA_LATENCY_PID_FILE, format!("{pid}\n"));
        return;
    }

    // Detached child process: keeps `dev` open until GameMode ends, battery discharges, or SIGTERM.
    unsafe {
        setsid();
    }
    if let Ok(null_f) = OpenOptions::new().read(true).write(true).open("/dev/null") {
        let fd = null_f.as_raw_fd();
        unsafe {
            dup2(fd, 0);
            dup2(fd, 1);
            dup2(fd, 2);
        }
    }
    let my_pid = std::process::id().to_string();
    let _ = fs::write(DMA_LATENCY_PID_FILE, format!("{my_pid}\n"));

    // Grace period on startup for caller state file, then watch until GameMode ends or unplugged.
    let mut checks = 0u32;
    loop {
        thread::sleep(Duration::from_secs(5));
        checks = checks.saturating_add(1);
        let pid_ok = fs::read_to_string(DMA_LATENCY_PID_FILE)
            .map(|s| s.trim() == my_pid)
            .unwrap_or(false);
        if !pid_ok || is_battery_discharging() {
            break;
        }
        if checks >= 2 && !any_gamemode_state_active() {
            break;
        }
    }
    drop(dev);
    let _ = fs::remove_file(DMA_LATENCY_PID_FILE);
    unsafe {
        _exit(0);
    }
}

/// Runs inside root helper (`--apply-hw <action>`) or dry-run preview.
/// Never executes any shell or reads untrusted user paths.
pub fn apply_hw_action(action: HwAction, dry_run: bool) {
    match action {
        HwAction::Eco => {
            release_cpu_dma_latency(dry_run);
            set_boost(false, dry_run);
            set_cpu_tuning(GovMode::Eco, true, "power", dry_run);
            set_acpi_platform_profile("power-saver", dry_run);
            set_nvidia_gpu(action, dry_run);
            set_amd_gpu("low", dry_run);
        }
        HwAction::Balanced => {
            release_cpu_dma_latency(dry_run);
            set_boost(true, dry_run);
            set_cpu_tuning(GovMode::Balanced, false, "balance_performance", dry_run);
            set_acpi_platform_profile("balanced", dry_run);
            set_nvidia_gpu(action, dry_run);
            set_amd_gpu("auto", dry_run);
            set_sysctl("/proc/sys/vm/swappiness", "60", dry_run);
            set_sysctl("/proc/sys/vm/compaction_proactiveness", "20", dry_run);
            set_sysctl("/proc/sys/vm/stat_interval", "1", dry_run);
        }
        HwAction::Compute => {
            release_cpu_dma_latency(dry_run);
            set_boost(true, dry_run);
            set_cpu_tuning(GovMode::Compute, false, "performance", dry_run);
            set_acpi_platform_profile("performance", dry_run);
            set_nvidia_gpu(action, dry_run);
            set_amd_gpu("high", dry_run);
            set_sysctl("/proc/sys/vm/swappiness", "10", dry_run);
        }
        HwAction::GameOn => {
            // Preserve warm pagecache/shaders (never drop_caches=3 which causes frame-time stutter).
            set_sysctl("/proc/sys/vm/swappiness", "10", dry_run);
            set_sysctl("/proc/sys/vm/compaction_proactiveness", "0", dry_run);
            set_sysctl("/proc/sys/vm/stat_interval", "10", dry_run);
            set_sysctl("/proc/sys/kernel/split_lock_mitigate", "0", dry_run);
            set_boost(true, dry_run);
            set_cpu_tuning(GovMode::Compute, false, "performance", dry_run);
            set_acpi_platform_profile("performance", dry_run);
            set_nvidia_gpu(action, dry_run);
            set_amd_gpu("high", dry_run);
            acquire_cpu_dma_latency(dry_run);
        }
        HwAction::GameOffEco => {
            release_cpu_dma_latency(dry_run);
            set_boost(false, dry_run);
            set_cpu_tuning(GovMode::Eco, true, "power", dry_run);
            set_acpi_platform_profile("power-saver", dry_run);
            set_nvidia_gpu(action, dry_run);
            set_amd_gpu("auto", dry_run);
            set_sysctl("/proc/sys/vm/swappiness", "60", dry_run);
            set_sysctl("/proc/sys/vm/compaction_proactiveness", "20", dry_run);
            set_sysctl("/proc/sys/vm/stat_interval", "1", dry_run);
        }
        HwAction::GameOffBalanced => {
            release_cpu_dma_latency(dry_run);
            set_boost(true, dry_run);
            set_cpu_tuning(GovMode::Balanced, false, "balance_performance", dry_run);
            set_acpi_platform_profile("balanced", dry_run);
            set_nvidia_gpu(action, dry_run);
            set_amd_gpu("auto", dry_run);
            set_sysctl("/proc/sys/vm/swappiness", "60", dry_run);
            set_sysctl("/proc/sys/vm/compaction_proactiveness", "20", dry_run);
            set_sysctl("/proc/sys/vm/stat_interval", "1", dry_run);
        }
    }
}

pub fn set_user_powerprofilesctl(target: &str, dry_run: bool) -> bool {
    if dry_run {
        eprintln!("  [dry] powerprofilesctl set {target}");
        return true;
    }
    Command::new("powerprofilesctl")
        .args(["set", target])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn set_user_nvidia_powermizer(mode: u8, dry_run: bool) {
    // nvidia-settings NV-CONTROL only exists under X11; skip wasted fork under pure Wayland.
    if std::env::var_os("WAYLAND_DISPLAY").is_some() || !nv_ok() {
        return;
    }
    let arg = format!("[gpu:0]/GPUPowerMizerMode={mode}");
    run_hw_cmd("nvidia-settings", &["-a", &arg], dry_run);
}

pub fn print_probe(current_profile: &str) {
    let (min_ghz, max_ghz) = cpu_freq_bounds_ghz();
    let epp = if epp_supported() { "yes" } else { "no" };
    let nv = if nv_ok() {
        format!(
            "yes ({}-{}W)",
            nv_power_limit("min").map_or("?".to_string(), |v| v.to_string()),
            nv_power_limit("max").map_or("?".to_string(), |v| v.to_string())
        )
    } else {
        "no".to_string()
    };
    let amd = if amd_gpu_ok() { "yes" } else { "no" };
    let plat_raw = read_trimmed(Path::new("/sys/firmware/acpi/platform_profile"));
    let plat = if plat_raw.is_empty() { "n/a" } else { &plat_raw };

    println!("cpu        : {}", cpu_name());
    println!("threads    : {}", cpu_threads());
    println!("driver     : {}", cpu_driver());
    println!("governors  : {}", cpu_governors().join(" "));
    println!("epp        : {epp}");
    println!("boost knob : {}", boost_kind().label());
    println!("clocks     : {min_ghz:.2} - {max_ghz:.2} GHz");
    println!("gpu nvidia : {nv}");
    println!("gpu amd    : {amd}");
    let helper = if Path::new("/usr/local/libexec/soberano-power-helper").is_file() {
        "installed (/usr/local/libexec/soberano-power-helper)"
    } else {
        "not installed (run install.sh for passwordless root tuning)"
    };
    println!("platform   : {plat}");
    println!("profile    : {current_profile}");
    println!("helper     : {helper}");
}
