use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

extern "C" {
    fn geteuid() -> u32;
    fn isatty(fd: i32) -> i32;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskSwap {
    pub path: String,
    pub swap_type: String, // "partition" | "file"
    pub size_bytes: u64,
    pub priority: i32,
}

#[derive(Debug, Clone)]
pub struct HibernateStatus {
    pub ready: bool,
    pub disk_state_supported: bool,
    pub lockdown_ok: bool,
    pub ram_bytes: u64,
    pub disk_swap_bytes: u64,
    pub cmdline_has_resume: bool,
    pub cmdline_has_offset: bool,
    pub needs_offset: bool,
    pub nvidia_present: bool,
    pub nvidia_kernel_notifiers: bool,
    pub nvidia_early_kms: bool,
    pub gpu_unlock_active: bool,
    pub nvidia_preserve_ok: bool,
    pub nvidia_services_ok: bool,
    pub bootloader_configured: bool,
    pub var_tmp_on_disk: bool,
    pub disk_space_ok: bool,
    pub blockers: Vec<String>,
}

impl HibernateStatus {
    pub fn to_json(&self) -> String {
        let blockers_json: Vec<String> = self
            .blockers
            .iter()
            .map(|b| format!("\"{}\"", b.replace('\\', "\\\\").replace('"', "\\\"")))
            .collect();
        format!(
            "{{\"ready\":{},\"disk_state_supported\":{},\"lockdown_ok\":{},\"ram_gib\":{:.2},\"disk_swap_gib\":{:.2},\"cmdline_has_resume\":{},\"cmdline_has_offset\":{},\"needs_offset\":{},\"nvidia_present\":{},\"nvidia_kernel_notifiers\":{},\"nvidia_early_kms\":{},\"gpu_unlock_active\":{},\"nvidia_preserve_ok\":{},\"nvidia_services_ok\":{},\"bootloader_configured\":{},\"var_tmp_on_disk\":{},\"disk_space_ok\":{},\"blockers\":[{}]}}",
            self.ready,
            self.disk_state_supported,
            self.lockdown_ok,
            self.ram_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
            self.disk_swap_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
            self.cmdline_has_resume,
            self.cmdline_has_offset,
            self.needs_offset,
            self.nvidia_present,
            self.nvidia_kernel_notifiers,
            self.nvidia_early_kms,
            self.gpu_unlock_active,
            self.nvidia_preserve_ok,
            self.nvidia_services_ok,
            self.bootloader_configured,
            self.var_tmp_on_disk,
            self.disk_space_ok,
            blockers_json.join(",")
        )
    }
}

pub fn choose_swapfile_gib(ram_bytes: u64, avail_bytes: u64) -> Result<(u64, bool), String> {
    const GIB: u64 = 1024 * 1024 * 1024;
    let ideal_gib = ram_bytes.div_ceil(GIB).max(8);
    let ideal_margin_gib = 12u64;
    if avail_bytes >= (ideal_gib + ideal_margin_gib) * GIB {
        return Ok((ideal_gib, false));
    }
    // Tight-disk fallback: compressed Linux hibernation images target ~40% of RAM,
    // and readiness checks accept >=50% RAM; aim for ~60% RAM (min 4 GiB) while
    // always keeping at least 8 GiB free on '/' for updates, kernels, and runtime.
    let min_gib = ((ram_bytes.saturating_mul(60)) / 100)
        .div_ceil(GIB)
        .max(ram_bytes.div_ceil(2 * GIB))
        .max(4);
    let min_margin_gib = 8u64;
    let min_needed_bytes = (min_gib + min_margin_gib) * GIB;
    if avail_bytes < min_needed_bytes {
        return Err(format!(
            "Espaço livre insuficiente em '/' ({:.1} GiB livres; mínimo {:.1} GiB para swapfile compacto de {min_gib} GiB + {min_margin_gib} GiB de margem). Use Suspender (RAM, 0 GB em disco) ou libere espaço.",
            avail_bytes as f64 / GIB as f64,
            min_needed_bytes as f64 / GIB as f64,
        ));
    }
    let alloc_gib = (avail_bytes / GIB)
        .saturating_sub(min_margin_gib)
        .clamp(min_gib, ideal_gib);
    Ok((alloc_gib, alloc_gib < ideal_gib))
}

pub fn parse_meminfo_total_kb(meminfo: &str) -> u64 {
    for line in meminfo.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            return kb;
        }
    }
    0
}

pub fn parse_proc_swaps(swaps: &str) -> Vec<DiskSwap> {
    let mut out = Vec::new();
    for (idx, line) in swaps.lines().enumerate() {
        if idx == 0 {
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 5 {
            continue;
        }
        let path = cols[0];
        if path.starts_with("/dev/zram") {
            continue;
        }
        let swap_type = cols[1];
        if swap_type != "partition" && swap_type != "file" {
            continue;
        }
        let size_kb = cols[2].parse::<u64>().unwrap_or(0);
        let priority = cols[4].parse::<i32>().unwrap_or(-1);
        out.push(DiskSwap {
            path: path.to_string(),
            swap_type: swap_type.to_string(),
            size_bytes: size_kb.saturating_mul(1024),
            priority,
        });
    }
    out
}

pub fn parse_cmdline_resume(cmdline: &str) -> (Option<String>, Option<u64>) {
    let mut resume = None;
    let mut offset = None;
    for tok in cmdline.split_whitespace() {
        if let Some(val) = tok.strip_prefix("resume=") {
            if !val.is_empty() {
                resume = Some(val.to_string());
            }
        } else if let Some(val) = tok.strip_prefix("resume_offset=") {
            if let Ok(n) = val.parse::<u64>() {
                offset = Some(n);
            }
        }
    }
    (resume, offset)
}

pub fn lockdown_allows_hibernate(raw: &str) -> bool {
    let t = raw.trim();
    t.is_empty() || t.contains("[none]")
}

pub fn parse_filefrag_first_offset(output: &str) -> Option<u64> {
    for line in output.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("0:") {
            continue;
        }
        // `filefrag -v` columns:
        // ext:   logical_offset:      physical_offset: length: ...
        //  0:        0..       0:   64684032..  64686079:      1:
        let mut colon_split = trimmed.split(':');
        let _ext = colon_split.next()?;
        let _logical = colon_split.next()?;
        let phys_field = colon_split.next()?.trim();
        let first_num = phys_field.split("..").next()?.trim();
        if let Ok(val) = first_num.parse::<u64>() {
            return Some(val);
        }
    }
    None
}

pub fn rewrite_cmdline_tokens(existing: &str, resume_val: &str, offset_val: Option<u64>) -> String {
    let mut parts: Vec<String> = existing
        .split_whitespace()
        .filter(|tok| !tok.starts_with("resume=") && !tok.starts_with("resume_offset="))
        .map(ToString::to_string)
        .collect();
    parts.push(format!("resume={resume_val}"));
    if let Some(off) = offset_val {
        parts.push(format!("resume_offset={off}"));
    }
    parts.join(" ")
}

pub fn update_quoted_cmdline_assignment(
    content: &str,
    prefix: &str,
    resume_val: &str,
    offset_val: Option<u64>,
) -> (String, bool) {
    let mut lines: Vec<String> = Vec::new();
    let mut found = false;
    let mut changed = false;

    for raw_line in content.lines() {
        let trimmed = raw_line.trim_start();
        if !found && !trimmed.starts_with('#') && trimmed.starts_with(prefix) {
            if let Some(first_q) = raw_line.find('"') {
                if let Some(last_q) = raw_line.rfind('"') {
                    if last_q > first_q {
                        found = true;
                        let inner = &raw_line[first_q + 1..last_q];
                        let updated_inner = rewrite_cmdline_tokens(inner, resume_val, offset_val);
                        if updated_inner != inner {
                            changed = true;
                        }
                        let mut rebuilt = String::new();
                        rebuilt.push_str(&raw_line[..first_q + 1]);
                        rebuilt.push_str(&updated_inner);
                        rebuilt.push_str(&raw_line[last_q..]);
                        lines.push(rebuilt);
                        continue;
                    }
                }
            }
        }
        lines.push(raw_line.to_string());
    }

    if !found {
        changed = true;
        let tokens = rewrite_cmdline_tokens("", resume_val, offset_val);
        lines.push(format!("{prefix}\"{tokens}\""));
    }

    let mut out = lines.join("\n");
    if content.ends_with('\n') || !out.is_empty() {
        out.push('\n');
    }
    (out, changed)
}

pub fn update_limine_boot_conf(
    content: &str,
    resume_val: &str,
    offset_val: Option<u64>,
) -> (String, usize) {
    let mut lines: Vec<String> = Vec::new();
    let mut edits = 0usize;

    for raw_line in content.lines() {
        let trimmed = raw_line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("cmdline:") {
            let cmd = rest.trim();
            // Do not rewrite diagnostic/EAC entries that force kernel lockdown or lack root=.
            if cmd.contains("root=")
                && !cmd.contains("lockdown=integrity")
                && !cmd.contains("lockdown=confidentiality")
            {
                let indent_len = raw_line.len() - trimmed.len();
                let indent = &raw_line[..indent_len];
                let updated = rewrite_cmdline_tokens(cmd, resume_val, offset_val);
                if updated != cmd {
                    edits += 1;
                }
                lines.push(format!("{indent}cmdline: {updated}"));
                continue;
            }
        }
        lines.push(raw_line.to_string());
    }

    let mut out = lines.join("\n");
    if content.ends_with('\n') || !out.is_empty() {
        out.push('\n');
    }
    (out, edits)
}

pub fn update_systemd_boot_entry(
    content: &str,
    resume_val: &str,
    offset_val: Option<u64>,
) -> (String, bool) {
    if content.contains("lockdown=integrity") || content.contains("lockdown=confidentiality") {
        return (content.to_string(), false);
    }
    let mut lines: Vec<String> = Vec::new();
    let mut changed = false;
    for raw_line in content.lines() {
        let trimmed = raw_line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("options") {
            if rest.starts_with(char::is_whitespace) && rest.contains("root=") {
                let indent_len = raw_line.len() - trimmed.len();
                let indent = &raw_line[..indent_len];
                let existing = rest.trim();
                let updated = rewrite_cmdline_tokens(existing, resume_val, offset_val);
                if updated != existing {
                    changed = true;
                }
                lines.push(format!("{indent}options {updated}"));
                continue;
            }
        }
        lines.push(raw_line.to_string());
    }
    let mut out = lines.join("\n");
    if content.ends_with('\n') || !out.is_empty() {
        out.push('\n');
    }
    (out, changed)
}

pub fn ensure_udev_resume_hook(mkinitcpio_conf: &str) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut changed = false;

    for raw_line in mkinitcpio_conf.lines() {
        let trimmed = raw_line.trim_start();
        if !trimmed.starts_with('#') && trimmed.starts_with("HOOKS=(") {
            if let (Some(open), Some(close)) = (raw_line.find('('), raw_line.rfind(')')) {
                if close > open {
                    let inner = &raw_line[open + 1..close];
                    let hooks: Vec<&str> = inner.split_whitespace().collect();
                    // `systemd` initramfs handles `resume=` natively; never inject legacy `resume` hook there.
                    if hooks.contains(&"systemd") || hooks.contains(&"resume") {
                        return None;
                    }
                    let mut next_hooks = Vec::with_capacity(hooks.len() + 1);
                    let mut inserted = false;
                    for h in &hooks {
                        next_hooks.push(*h);
                        if *h == "filesystems" {
                            next_hooks.push("resume");
                            inserted = true;
                        }
                    }
                    if !inserted {
                        next_hooks.push("resume");
                    }
                    let mut rebuilt = String::new();
                    rebuilt.push_str(&raw_line[..open + 1]);
                    rebuilt.push_str(&next_hooks.join(" "));
                    rebuilt.push_str(&raw_line[close..]);
                    lines.push(rebuilt);
                    changed = true;
                    continue;
                }
            }
        }
        lines.push(raw_line.to_string());
    }

    if !changed {
        return None;
    }
    let mut out = lines.join("\n");
    if mkinitcpio_conf.ends_with('\n') || !out.is_empty() {
        out.push('\n');
    }
    Some(out)
}

fn detect_nvidia_gpu() -> bool {
    if Path::new("/proc/driver/nvidia/version").exists() {
        return true;
    }
    if let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") {
        for entry in entries.flatten() {
            let p = entry.path();
            let vendor = fs::read_to_string(p.join("vendor")).unwrap_or_default();
            let class = fs::read_to_string(p.join("class")).unwrap_or_default();
            if vendor.trim().eq_ignore_ascii_case("0x10de") && class.trim().starts_with("0x03") {
                return true;
            }
        }
    }
    false
}

pub fn parse_mkinitcpio_has_nvidia(conf: &str) -> bool {
    for raw in conf.lines() {
        let t = raw.trim();
        if t.starts_with('#') {
            continue;
        }
        if t.starts_with("MODULES=(") || t.starts_with("MODULES+=(") {
            if let (Some(open), Some(close)) = (t.find('('), t.rfind(')')) {
                if close > open {
                    let inner = &t[open + 1..close];
                    for modname in inner.split_whitespace() {
                        let clean = modname.trim_matches('"').trim_matches('\'');
                        if matches!(
                            clean,
                            "nvidia" | "nvidia_modeset" | "nvidia_uvm" | "nvidia_drm"
                        ) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn detect_nvidia_early_kms() -> bool {
    if let Ok(main_conf) = fs::read_to_string("/etc/mkinitcpio.conf") {
        if parse_mkinitcpio_has_nvidia(&main_conf) {
            return true;
        }
    }
    if let Ok(rd) = fs::read_dir("/etc/mkinitcpio.conf.d") {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.extension().and_then(|s| s.to_str()) == Some("conf") {
                if let Ok(txt) = fs::read_to_string(&p) {
                    if parse_mkinitcpio_has_nvidia(&txt) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn detect_nvidia_kernel_suspend_notifiers() -> Option<bool> {
    let sys_p = Path::new("/sys/module/nvidia/parameters/NVreg_UseKernelSuspendNotifiers");
    if let Ok(raw) = fs::read_to_string(sys_p) {
        let v = raw.trim();
        return Some(v == "1" || v.eq_ignore_ascii_case("y"));
    }
    if let Ok(params) = fs::read_to_string("/proc/driver/nvidia/params") {
        for line in params.lines() {
            if let Some(rest) = line.strip_prefix("UseKernelSuspendNotifiers:") {
                return Some(rest.trim() == "1");
            }
        }
    }
    None
}

fn detect_gpu_unlock_active(cmdline: &str) -> bool {
    cmdline.split_whitespace().any(|t| t.starts_with("gpu_unlock.targets="))
        || Path::new("/sys/module/gpu_unlock").exists()
}

fn nvidia_preserve_ready(kernel_notifiers: bool) -> bool {
    let sys_param = fs::read_to_string(
        "/sys/module/nvidia/parameters/NVreg_PreserveVideoMemoryAllocations",
    )
    .unwrap_or_default();
    let proc_params = fs::read_to_string("/proc/driver/nvidia/params").unwrap_or_default();
    let preserve_val = sys_param.trim();
    if kernel_notifiers {
        // NVIDIA 595+/620+ uses `2` (auto with kernel suspend notifiers) or `1`.
        return preserve_val == "1"
            || preserve_val == "2"
            || proc_params.lines().any(|l| {
                l.starts_with("PreserveVideoMemoryAllocations:")
                    && (l.ends_with(": 1") || l.ends_with(": 2"))
            });
    }
    let has_preserve_1 = preserve_val == "1"
        || proc_params
            .lines()
            .any(|l| l.starts_with("PreserveVideoMemoryAllocations:") && l.ends_with(": 1"));
    let has_temp_var = proc_params
        .lines()
        .any(|l| l.starts_with("TemporaryFilePath:") && l.contains("/var/tmp"));
    has_preserve_1 && has_temp_var
}

fn service_is_enabled(unit: &str) -> bool {
    Command::new("systemctl")
        .args(["is-enabled", "--quiet", unit])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn findmnt_fstype(target: &str) -> String {
    Command::new("findmnt")
        .args(["-n", "-o", "FSTYPE", "-T", target])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn findmnt_root_uuid() -> String {
    Command::new("findmnt")
        .args(["-n", "-o", "UUID", "/"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn bootloader_has_resume_configured() -> bool {
    for p in [
        "/etc/default/limine",
        "/boot/limine.conf",
        "/boot/limine/limine.conf",
        "/efi/limine.conf",
        "/etc/default/grub",
    ] {
        if let Ok(txt) = fs::read_to_string(p) {
            if txt.contains("resume=") {
                return true;
            }
        }
    }
    for dir in ["/boot/loader/entries", "/efi/loader/entries"] {
        if let Ok(rd) = fs::read_dir(dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("conf") {
                    if let Ok(txt) = fs::read_to_string(&p) {
                        if txt.contains("resume=") {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

pub fn probe_hibernate_readiness() -> HibernateStatus {
    let sys_state = fs::read_to_string("/sys/power/state").unwrap_or_default();
    let disk_state_supported = sys_state.split_whitespace().any(|w| w == "disk");

    let lockdown_raw = fs::read_to_string("/sys/kernel/security/lockdown").unwrap_or_default();
    let lockdown_ok = lockdown_allows_hibernate(&lockdown_raw);

    let meminfo = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let ram_bytes = parse_meminfo_total_kb(&meminfo).saturating_mul(1024);

    let swaps_raw = fs::read_to_string("/proc/swaps").unwrap_or_default();
    let disk_swaps = parse_proc_swaps(&swaps_raw);
    let disk_swap_bytes: u64 = disk_swaps.iter().map(|s| s.size_bytes).sum();
    let needs_offset = !disk_swaps.is_empty() && disk_swaps.iter().all(|s| s.swap_type == "file");

    let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let (res_opt, off_opt) = parse_cmdline_resume(&cmdline);
    let cmdline_has_resume = res_opt.is_some();
    let cmdline_has_offset = off_opt.is_some();

    let nvidia_present = detect_nvidia_gpu();
    let kernel_notifiers_opt = if nvidia_present {
        detect_nvidia_kernel_suspend_notifiers()
    } else {
        None
    };
    let nvidia_kernel_notifiers = kernel_notifiers_opt.unwrap_or(false);
    let nvidia_early_kms = if nvidia_present {
        detect_nvidia_early_kms()
    } else {
        false
    };
    let gpu_unlock_active = if nvidia_present {
        detect_gpu_unlock_active(&cmdline)
    } else {
        false
    };

    let nvidia_preserve_ok = if nvidia_present {
        nvidia_preserve_ready(nvidia_kernel_notifiers)
    } else {
        true
    };
    let legacy_svcs_any_enabled = if nvidia_present {
        service_is_enabled("nvidia-hibernate.service")
            || service_is_enabled("nvidia-resume.service")
            || service_is_enabled("nvidia-suspend.service")
    } else {
        false
    };
    let legacy_svcs_all_enabled = if nvidia_present {
        service_is_enabled("nvidia-hibernate.service")
            && service_is_enabled("nvidia-resume.service")
            && service_is_enabled("nvidia-suspend.service")
    } else {
        true
    };
    let nvidia_services_ok = if nvidia_present {
        if nvidia_kernel_notifiers {
            !legacy_svcs_any_enabled
        } else {
            legacy_svcs_all_enabled
        }
    } else {
        true
    };

    let var_tmp_fs = findmnt_fstype("/var/tmp");
    let var_tmp_on_disk = !var_tmp_fs.is_empty() && var_tmp_fs != "tmpfs";
    let bootloader_configured = bootloader_has_resume_configured();
    let space_check = if disk_swap_bytes == 0 {
        choose_swapfile_gib(ram_bytes, root_avail_bytes())
    } else {
        Ok((0, false))
    };
    let disk_space_ok = space_check.is_ok();

    let mut blockers = Vec::new();
    if !disk_state_supported {
        blockers.push("Kernel/firmware não expõe estado S4 ('disk' em /sys/power/state)".to_string());
    }
    if !lockdown_ok {
        blockers.push("Kernel com lockdown ativo (Secure Boot/EAC bloqueia hibernação)".to_string());
    }
    if disk_swap_bytes == 0 {
        match space_check {
            Ok(_) => blockers.push("Sem swap persistente em disco (sistema apenas em ZRAM)".to_string()),
            Err(space_err) => blockers.push(space_err),
        }
    } else if ram_bytes > 0 && disk_swap_bytes < ram_bytes / 2 {
        blockers.push("Swap em disco menor que 50% da RAM".to_string());
    }
    if !cmdline_has_resume || (needs_offset && !cmdline_has_offset) {
        if bootloader_configured {
            blockers.push("Boot já configurado no disco — reinicie 1x para ativar resume= no kernel".to_string());
        } else {
            blockers.push("Parâmetros resume=/resume_offset= ausentes na linha do kernel".to_string());
        }
    }
    if nvidia_present {
        if nvidia_early_kms {
            blockers.push("Initramfs carrega Early KMS NVIDIA (ex.: 10-chwd.conf), incompatível com retomada S4".to_string());
        }
        if gpu_unlock_active {
            blockers.push("Módulo gpu_unlock ativo (suporta apenas S3 Suspender; ignora PM_POST_HIBERNATION)".to_string());
        }
        if !nvidia_kernel_notifiers && !var_tmp_on_disk {
            blockers.push("/var/tmp está em tmpfs/RAM em vez de disco para VRAM NVIDIA".to_string());
        }
        if !nvidia_preserve_ok {
            if nvidia_kernel_notifiers {
                blockers.push("Driver NVIDIA exige NVreg_UseKernelSuspendNotifiers=1".to_string());
            } else if Path::new("/etc/modprobe.d/60-soberano-nvidia-hibernate.conf").exists() {
                blockers.push("NVIDIA PreserveVideoMemoryAllocations=1 pendente de reinício".to_string());
            } else {
                blockers.push("NVIDIA legado precisa PreserveVideoMemoryAllocations=1 + TemporaryFilePath=/var/tmp".to_string());
            }
        }
        if !nvidia_services_ok {
            if nvidia_kernel_notifiers {
                blockers.push("Serviços legados nvidia-{hibernate,resume,suspend}.service conflitam com UseKernelSuspendNotifiers=1".to_string());
            } else {
                blockers.push("Serviços nvidia-{hibernate,resume,suspend}.service desabilitados".to_string());
            }
        }
    }

    let ready = blockers.is_empty();
    HibernateStatus {
        ready,
        disk_state_supported,
        lockdown_ok,
        ram_bytes,
        disk_swap_bytes,
        cmdline_has_resume,
        cmdline_has_offset,
        needs_offset,
        nvidia_present,
        nvidia_kernel_notifiers,
        nvidia_early_kms,
        gpu_unlock_active,
        nvidia_preserve_ok,
        nvidia_services_ok,
        bootloader_configured,
        var_tmp_on_disk,
        disk_space_ok,
        blockers,
    }
}

pub fn print_hibernate_status(json_mode: bool) -> i32 {
    let st = probe_hibernate_readiness();
    if json_mode {
        println!("{}", st.to_json());
        return if st.ready { 0 } else { 1 };
    }
    let ram_gib = st.ram_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let swap_gib = st.disk_swap_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    println!("Soberano Hibernate Diagnostics");
    println!("  estado           : {}", if st.ready { "PRONTO" } else { "PENDENTE" });
    println!("  ram / swap disco : {ram_gib:.1} GiB / {swap_gib:.1} GiB (ZRAM ignorado)");
    println!("  kernel disk/S4   : {}", if st.disk_state_supported { "sim" } else { "não" });
    println!("  lockdown         : {}", if st.lockdown_ok { "none (ok)" } else { "bloqueado" });
    println!(
        "  cmdline resume=  : {} (offset: {})",
        if st.cmdline_has_resume { "ativo" } else { "ausente" },
        if st.cmdline_has_offset || !st.needs_offset { "ok" } else { "ausente" }
    );
    if st.nvidia_present {
        println!(
            "  gpu nvidia       : notifiers={} • early_kms={} • gpu_unlock={} • preserve={} • servicos={}",
            st.nvidia_kernel_notifiers,
            st.nvidia_early_kms,
            st.gpu_unlock_active,
            st.nvidia_preserve_ok,
            st.nvidia_services_ok
        );
    } else {
        println!("  gpu              : AMD/Intel (suporte DRM nativo)");
    }
    if !st.blockers.is_empty() {
        println!("  pendencias:");
        for b in &st.blockers {
            println!("    - {b}");
        }
    }
    if st.ready { 0 } else { 1 }
}

fn spawn_terminal_setup() {
    let exe = env::current_exe()
        .ok()
        .and_then(|p| fs::canonicalize(p).ok())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "soberano-power-rs".to_string());
    let cmd = format!(
        "\"{exe}\" --hibernate-setup; echo ''; read -n1 -r -p 'Pressione qualquer tecla para fechar...'"
    );
    let _ = Command::new("kitty")
        .args(["--class", "float_monitor", "-e", "bash", "-lc", &cmd])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn trigger_hibernate(suspend_then: bool, dry_run: bool) -> i32 {
    let st = probe_hibernate_readiness();
    if !st.ready {
        let msg = if st.blockers.is_empty() {
            "Hibernação não está pronta nesta máquina.".to_string()
        } else {
            st.blockers.join(" • ")
        };
        if dry_run {
            eprintln!("  [dry] Hibernação bloqueada: {msg}");
            return 1;
        }
        let _ = Command::new("notify-send")
            .args([
                "-u",
                "normal",
                "-a",
                "Soberano Power",
                "Hibernação Pendente",
                &msg,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        // Launch guided interactive setup ONLY when configuration on disk is fixable
        // (never loop or prompt sudo if Early KMS, gpu_unlock, low disk, or EAC lockdown blocks S4).
        if st.lockdown_ok
            && st.disk_state_supported
            && !st.nvidia_early_kms
            && !st.gpu_unlock_active
            && st.disk_space_ok
            && (!st.bootloader_configured || st.disk_swap_bytes == 0 || (st.nvidia_present && !st.nvidia_services_ok))
        {
            spawn_terminal_setup();
        }
        return 1;
    }

    let verb = if suspend_then {
        "suspend-then-hibernate"
    } else {
        "hibernate"
    };
    if dry_run {
        eprintln!("  [dry] systemctl {verb}");
        return 0;
    }
    let ok = Command::new("systemctl")
        .arg(verb)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok { 0 } else { 1 }
}

fn run_status(prog: &str, args: &[&str]) -> bool {
    Command::new(prog)
        .args(args)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_capture(prog: &str, args: &[&str]) -> Option<String> {
    Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

fn root_avail_bytes() -> u64 {
    run_capture("df", &["-B1", "--output=avail", "/"])
        .and_then(|out| out.lines().nth(1)?.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

fn backup_file_ts(path: &Path) {
    if !path.is_file() {
        return;
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".soberano-bak.{ts}"));
    let dst = path.with_file_name(name);
    let _ = fs::copy(path, dst);
}

fn cmd_exists(bin: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {bin} >/dev/null 2>&1")])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn run_hibernate_setup(dry_run: bool) -> i32 {
    let is_root = unsafe { geteuid() == 0 };
    if !is_root && !dry_run {
        if unsafe { isatty(0) == 0 } {
            eprintln!("Erro: --hibernate-setup requer um terminal interativo (TTY) ou execução como root.");
            return 1;
        }
        let exe = env::current_exe()
            .ok()
            .and_then(|p| fs::canonicalize(p).ok())
            .unwrap_or_else(|| PathBuf::from("soberano-power-rs"));
        println!(":: Solicitando permissão administrativa via sudo para configurar hibernação segura...");
        let st = Command::new("sudo") /* interactive-setup-only */
            .arg(exe)
            .arg("--hibernate-setup")
            .status();
        return st.map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    }

    let st = probe_hibernate_readiness();
    if !st.disk_state_supported {
        eprintln!("✗ Este hardware/kernel não suporta hibernação em disco (/sys/power/state sem 'disk').");
        return 1;
    }
    if !st.lockdown_ok {
        eprintln!("✗ Kernel em modo lockdown (EAC/Secure Boot). Reinicie na entrada padrão antes de configurar hibernação.");
        return 1;
    }
    if st.gpu_unlock_active {
        eprintln!("✗ gpu_unlock ativo neste boot: o módulo só re-desbloqueia em S3 (PM_POST_SUSPEND) e não suporta S4 (PM_POST_HIBERNATION). Use Suspender (RAM).");
        return 1;
    }
    if st.nvidia_present && st.nvidia_early_kms {
        eprintln!("✗ Initramfs carrega Early KMS NVIDIA (ex.: /etc/mkinitcpio.conf.d/10-chwd.conf), o que causa tela preta na retomada S4. Use Suspender (S3, ~1-2s) ou remova nvidia* do initramfs antes.");
        return 1;
    }

    let root_fs = findmnt_fstype("/");
    let root_uuid = findmnt_root_uuid();

    // 1. Reuse existing non-zram swap >= 50% RAM, or create safe swapfile on ext4/xfs/btrfs
    let swaps_raw = fs::read_to_string("/proc/swaps").unwrap_or_default();
    let disk_swaps = parse_proc_swaps(&swaps_raw);
    let existing_ok = disk_swaps
        .iter()
        .find(|s| s.size_bytes >= st.ram_bytes / 2 && st.ram_bytes > 0)
        .cloned();

    let (resume_spec, offset_spec) = if let Some(sw) = existing_ok {
        println!(
            "✓ Reaproveitando swap existente em disco: {} ({:.1} GiB, tipo {})",
            sw.path,
            sw.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
            sw.swap_type
        );
        if sw.swap_type == "partition" {
            let uuid = run_capture("blkid", &["-s", "UUID", "-o", "value", &sw.path])
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if uuid.is_empty() {
                eprintln!("✗ Não foi possível descobrir o UUID da partição swap {}.", sw.path);
                return 1;
            }
            (format!("UUID={uuid}"), None)
        } else {
            let off = if root_fs == "btrfs" {
                run_capture("btrfs", &["inspect-internal", "map-swapfile", "-r", &sw.path])
                    .and_then(|s| s.trim().parse::<u64>().ok())
            } else {
                run_capture("filefrag", &["-v", &sw.path])
                    .and_then(|o| parse_filefrag_first_offset(&o))
            };
            let part_uuid = run_capture("findmnt", &["-no", "UUID", "-T", &sw.path])
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| root_uuid.clone());
            if part_uuid.is_empty() {
                eprintln!("✗ Não foi possível identificar o UUID do filesystem de {}.", sw.path);
                return 1;
            }
            if dry_run && off.is_none() {
                println!(
                    "  [dry] resume=UUID={part_uuid} resume_offset=<requer root para ler filefrag de {}>",
                    sw.path
                );
                return 0;
            }
            let Some(off_val) = off else {
                eprintln!("✗ Falha ao calcular resume_offset de {}.", sw.path);
                return 1;
            };
            (format!("UUID={part_uuid}"), Some(off_val))
        }
    } else {
        let avail = root_avail_bytes();
        let (swap_gib, is_compact) = match choose_swapfile_gib(st.ram_bytes, avail) {
            Ok(v) => v,
            Err(msg) => {
                eprintln!("✗ {msg}");
                return 1;
            }
        };
        if root_uuid.is_empty() {
            eprintln!("✗ Não foi possível identificar o UUID da raiz '/'.");
            return 1;
        }
        let swap_path = if root_fs == "btrfs" {
            "/swap/swapfile"
        } else {
            "/swapfile"
        };
        if is_compact {
            println!(
                ":: Disco enxuto detectado — criando swapfile compacto em {swap_path} ({swap_gib} GiB para imagem comprimida, pri=10, preservando >= 8 GiB livres em '/')..."
            );
        } else {
            println!(":: Criando swapfile dedicado para hibernação em {swap_path} ({swap_gib} GiB, pri=10 abaixo do ZRAM)...");
        }
        if dry_run {
            if Path::new(swap_path).exists() {
                println!("  [dry] substituiria swapfile insuficiente existente em {swap_path} por {swap_gib} GiB");
            }
            return 0;
        }
        if Path::new(swap_path).exists() {
            println!(":: Substituindo swapfile insuficiente existente em {swap_path}...");
            let _ = run_status("swapoff", &[swap_path]);
            if let Err(e) = fs::remove_file(swap_path) {
                eprintln!("✗ Falha ao remover swapfile antigo {swap_path}: {e}");
                return 1;
            }
        }
        if root_fs == "btrfs" {
            if !Path::new("/swap").exists() && !run_status("btrfs", &["subvolume", "create", "/swap"]) {
                eprintln!("✗ Falha ao criar subvolume Btrfs /swap (necessário para hibernação segura sem snapshots).");
                return 1;
            }
            let _ = run_status("chattr", &["+C", "/swap"]);
            if !run_status(
                "btrfs",
                &["filesystem", "mkswapfile", "--size", &format!("{swap_gib}g"), swap_path],
            ) {
                eprintln!("✗ Falha ao criar swapfile Btrfs com 'btrfs filesystem mkswapfile'.");
                return 1;
            }
        } else if root_fs == "ext4" || root_fs == "xfs" {
            let ok_alloc = run_status("fallocate", &["-l", &format!("{swap_gib}G"), swap_path])
                || run_status(
                    "dd",
                    &[
                        "if=/dev/zero",
                        &format!("of={swap_path}"),
                        "bs=1M",
                        &format!("count={}", swap_gib * 1024),
                        "status=progress",
                    ],
                );
            if !ok_alloc || !run_status("chmod", &["0600", swap_path]) || !run_status("mkswap", &["-U", "clear", swap_path]) {
                eprintln!("✗ Falha ao criar/formatar {swap_path}.");
                return 1;
            }
        } else {
            eprintln!("✗ Filesystem raiz '{root_fs}' não suportado automaticamente para swapfile.");
            return 1;
        }
        if !run_status("swapon", &["--priority", "10", swap_path]) {
            eprintln!("✗ Falha ao ativar swapfile {swap_path} com swapon.");
            return 1;
        }
        let fstab_path = Path::new("/etc/fstab");
        let fstab = fs::read_to_string(fstab_path).unwrap_or_default();
        if !fstab.lines().any(|l| {
            let t = l.trim_start();
            !t.starts_with('#') && t.split_whitespace().next() == Some(swap_path)
        }) {
            backup_file_ts(fstab_path);
            let mut next_fstab = fstab;
            if !next_fstab.ends_with('\n') && !next_fstab.is_empty() {
                next_fstab.push('\n');
            }
            next_fstab.push_str(&format!("{swap_path} none swap defaults,pri=10 0 0\n"));
            if let Err(e) = fs::write(fstab_path, next_fstab) {
                eprintln!("✗ Falha ao atualizar /etc/fstab: {e}");
                return 1;
            }
        }
        let off = if root_fs == "btrfs" {
            run_capture("btrfs", &["inspect-internal", "map-swapfile", "-r", swap_path])
                .and_then(|s| s.trim().parse::<u64>().ok())
        } else {
            run_capture("filefrag", &["-v", swap_path])
                .and_then(|o| parse_filefrag_first_offset(&o))
        };
        let Some(off_val) = off else {
            eprintln!("✗ Falha ao calcular resume_offset após criar {swap_path}.");
            return 1;
        };
        (format!("UUID={root_uuid}"), Some(off_val))
    };

    if dry_run {
        println!(
            "  [dry] resume={resume_spec}{}",
            offset_spec.map(|o| format!(" resume_offset={o}")).unwrap_or_default()
        );
        return 0;
    }

    // 2. Write systemd sleep policy (suspend -> hibernate 30min, clean platform shutdown)
    let sleep_dir = Path::new("/etc/systemd/sleep.conf.d");
    let _ = fs::create_dir_all(sleep_dir);
    let sleep_conf = "\
# Managed by soberano-power-rs --hibernate-setup
[Sleep]
AllowSuspend=yes
AllowHibernation=yes
AllowSuspendThenHibernate=yes
HibernateMode=platform shutdown
HibernateDelaySec=30min
";
    if let Err(e) = fs::write(sleep_dir.join("50-soberano-hibernate.conf"), sleep_conf) {
        eprintln!("✗ Erro ao gravar sleep.conf.d: {e}");
        return 1;
    }
    println!("✓ Política systemd configurada em /etc/systemd/sleep.conf.d/50-soberano-hibernate.conf");

    // 3. Configure NVIDIA power path ONLY if NVIDIA GPU exists (595+/620+ kernel notifiers vs legacy services)
    let mut need_initramfs_rebuild = false;
    if st.nvidia_present {
        let mod_path = Path::new("/etc/modprobe.d/60-soberano-nvidia-hibernate.conf");
        if st.nvidia_kernel_notifiers {
            for svc in [
                "nvidia-suspend.service",
                "nvidia-hibernate.service",
                "nvidia-resume.service",
                "nvidia-suspend-then-hibernate.service",
            ] {
                if service_is_enabled(svc) {
                    let _ = run_status("systemctl", &["disable", svc]);
                }
            }
            if mod_path.exists() && fs::remove_file(mod_path).is_ok() {
                need_initramfs_rebuild = true;
            }
            println!("✓ NVIDIA 595+/620+: usando NVreg_UseKernelSuspendNotifiers=1 nativo (serviços legados desativados)");
        } else {
            if !st.var_tmp_on_disk {
                eprintln!("✗ /var/tmp não está em disco persistente; abortando setup NVIDIA para não estourar RAM.");
                return 1;
            }
            let mod_body = "\
# Managed by soberano-power-rs --hibernate-setup
# Preserves full NVIDIA VRAM to disk (/var/tmp) across Wayland/Hyprland suspend & hibernate.
options nvidia NVreg_PreserveVideoMemoryAllocations=1 NVreg_TemporaryFilePath=/var/tmp
";
            let mod_changed = fs::read_to_string(mod_path).ok().as_deref() != Some(mod_body);
            if mod_changed {
                let _ = fs::create_dir_all("/etc/modprobe.d");
                if let Err(e) = fs::write(mod_path, mod_body) {
                    eprintln!("✗ Erro ao gravar {}: {e}", mod_path.display());
                    return 1;
                }
                need_initramfs_rebuild = true;
            }
            for svc in [
                "nvidia-suspend.service",
                "nvidia-hibernate.service",
                "nvidia-resume.service",
                "nvidia-suspend-then-hibernate.service",
            ] {
                if Path::new(&format!("/usr/lib/systemd/system/{svc}")).exists() {
                    let _ = run_status("systemctl", &["enable", svc]);
                }
            }
            println!("✓ NVIDIA legado: VRAM preservation (/var/tmp) e serviços systemd habilitados");
        }
    }

    // 4. Update mkinitcpio only for udev-based initramfs (`systemd` hook already supports `resume=`)
    let mkinit_path = Path::new("/etc/mkinitcpio.conf");
    if mkinit_path.is_file() {
        if let Ok(mk_raw) = fs::read_to_string(mkinit_path) {
            if let Some(updated_mk) = ensure_udev_resume_hook(&mk_raw) {
                backup_file_ts(mkinit_path);
                if fs::write(mkinit_path, updated_mk).is_ok() {
                    need_initramfs_rebuild = true;
                    println!("✓ Hook 'resume' adicionado ao /etc/mkinitcpio.conf");
                }
            }
        }
    }

    // 5. Bootloader defaults + initramfs rebuild + live bootloader entry alignment
    let mut updated_any_loader = false;
    let limine_def = Path::new("/etc/default/limine");
    if limine_def.is_file() {
        if let Ok(raw) = fs::read_to_string(limine_def) {
            let (next, chg) =
                update_quoted_cmdline_assignment(&raw, "KERNEL_CMDLINE[default]+=", &resume_spec, offset_spec);
            if chg {
                backup_file_ts(limine_def);
                if fs::write(limine_def, next).is_ok() {
                    println!("✓ Atualizado KERNEL_CMDLINE[default] em /etc/default/limine");
                }
            }
        }
    }

    let has_mkinit_presets = fs::read_dir("/etc/mkinitcpio.d")
        .map(|rd| {
            rd.flatten()
                .any(|e| e.path().extension().and_then(|s| s.to_str()) == Some("preset"))
        })
        .unwrap_or(false);
    let mut ran_limine_mkinitcpio = false;
    if need_initramfs_rebuild {
        if cmd_exists("limine-mkinitcpio") && !has_mkinit_presets {
            println!(":: Atualizando initramfs e Limine (limine-mkinitcpio)...");
            if run_status("limine-mkinitcpio", &[]) {
                ran_limine_mkinitcpio = true;
            }
        } else if cmd_exists("mkinitcpio") {
            println!(":: Atualizando initramfs (mkinitcpio -P)...");
            let _ = run_status("mkinitcpio", &["-P"]);
        }
    }

    let mut enrolled_limine = ran_limine_mkinitcpio;
    for lconf_str in [
        "/boot/limine.conf",
        "/boot/limine/limine.conf",
        "/efi/limine.conf",
        "/efi/limine/limine.conf",
    ] {
        let lconf = Path::new(lconf_str);
        if lconf.is_file() {
            let mut need_enroll = !enrolled_limine;
            if let Ok(raw) = fs::read_to_string(lconf) {
                let (next, edits) = update_limine_boot_conf(&raw, &resume_spec, offset_spec);
                if edits > 0 {
                    backup_file_ts(lconf);
                    if fs::write(lconf, next).is_ok() {
                        updated_any_loader = true;
                        need_enroll = true;
                        println!("✓ {edits} entrada(s) atualizada(s) em {lconf_str}");
                    }
                } else {
                    updated_any_loader = true;
                }
            }
            if need_enroll && cmd_exists("limine-enroll-config") {
                enrolled_limine = true;
                let _ = run_status("limine-enroll-config", &[]);
            }
        }
    }

    for sd_dir in ["/boot/loader/entries", "/efi/loader/entries"] {
        let p = Path::new(sd_dir);
        if p.is_dir() {
            if let Ok(rd) = fs::read_dir(p) {
                for ent in rd.flatten() {
                    let ep = ent.path();
                    let name = ep.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if !name.ends_with(".conf") || name.contains("fallback") || name.contains("rescue") {
                        continue;
                    }
                    if let Ok(raw) = fs::read_to_string(&ep) {
                        let (next, chg) = update_systemd_boot_entry(&raw, &resume_spec, offset_spec);
                        if chg {
                            backup_file_ts(&ep);
                            if fs::write(&ep, next).is_ok() {
                                println!("✓ Atualizada entrada systemd-boot {}", ep.display());
                            }
                        }
                        if raw.contains("root=") && !raw.contains("lockdown=") {
                            updated_any_loader = true;
                        }
                    }
                }
            }
        }
    }

    let grub_def = Path::new("/etc/default/grub");
    if grub_def.is_file() {
        if let Ok(raw) = fs::read_to_string(grub_def) {
            let (next, chg) =
                update_quoted_cmdline_assignment(&raw, "GRUB_CMDLINE_LINUX_DEFAULT=", &resume_spec, offset_spec);
            if chg {
                backup_file_ts(grub_def);
                if fs::write(grub_def, next).is_ok() && Path::new("/boot/grub/grub.cfg").exists() {
                    let _ = run_status("grub-mkconfig", &["-o", "/boot/grub/grub.cfg"]);
                    println!("✓ Atualizado /etc/default/grub e regenerado /boot/grub/grub.cfg");
                }
            }
            updated_any_loader = true;
        }
    }

    if !updated_any_loader {
        eprintln!(
            "! Bootloader automático não reconhecido. Adicione manualmente aos parâmetros do kernel:\n  resume={resume_spec}{}",
            offset_spec.map(|o| format!(" resume_offset={o}")).unwrap_or_default()
        );
    }

    let after = probe_hibernate_readiness();
    if after.ready {
        println!("✓ Hibernação 100% pronta e ativa agora!");
    } else {
        let off_msg = offset_spec
            .map(|o| format!(" resume_offset={o}"))
            .unwrap_or_default();
        println!(
            "✓ Configuração salva! Reinicie o computador 1x para carregar resume={resume_spec}{off_msg} no kernel."
        );
    }
    let _ = std::io::stdout().flush();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_proc_swaps_skips_zram_and_reads_disk_swap() {
        let sample = "\
Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority
/swapfile                               file\t\t33554428\t98720\t\t10
/dev/zram0                              partition\t15922172\t4356896\t\t100
";
        let got = parse_proc_swaps(sample);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, "/swapfile");
        assert_eq!(got[0].swap_type, "file");
        assert_eq!(got[0].priority, 10);
        assert_eq!(got[0].size_bytes, 33_554_428 * 1024);
    }

    #[test]
    fn parse_filefrag_extracts_first_physical_offset() {
        let sample = "\
Filesystem type is: ef53
File size of /swapfile is 34359738368 (8388608 blocks of 4096 bytes)
 ext:     logical_offset:        physical_offset: length:   expected: flags:
   0:        0..       0:   64684032..  64686079:      1:            
   1:        1..    2047:   64684033..  64686079:   2047:             unwritten
";
        assert_eq!(parse_filefrag_first_offset(sample), Some(64_684_032));
    }

    #[test]
    fn limine_updater_preserves_custom_gpu_unlock_and_skips_lockdown() {
        let sample = "\
  //linux-cachyos
  cmdline: quiet nowatchdog splash rw root=UUID=abc
  //linux-cachyos (GPU AI Unlocked)
  cmdline: quiet nowatchdog splash rw root=UUID=abc gpu_unlock.targets=0000:01:00.0
  //EAC Lockdown
  cmdline: quiet root=UUID=abc lockdown=integrity
";
        let (out, edits) = update_limine_boot_conf(sample, "UUID=abc", Some(64684032));
        assert_eq!(edits, 2);
        assert!(out.contains("cmdline: quiet nowatchdog splash rw root=UUID=abc resume=UUID=abc resume_offset=64684032"));
        assert!(out.contains("gpu_unlock.targets=0000:01:00.0 resume=UUID=abc resume_offset=64684032"));
        assert!(out.contains("lockdown=integrity\n"));
        assert!(!out.contains("lockdown=integrity resume="));
    }

    #[test]
    fn mkinitcpio_skips_systemd_and_injects_only_udev() {
        let sd = "HOOKS=(base systemd autodetect microcode filesystems fsck)\n";
        assert_eq!(ensure_udev_resume_hook(sd), None);

        let udev = "HOOKS=(base udev autodetect block filesystems fsck)\n";
        assert_eq!(
            ensure_udev_resume_hook(udev).as_deref(),
            Some("HOOKS=(base udev autodetect block filesystems resume fsck)\n")
        );
    }

    #[test]
    fn early_kms_and_gpu_unlock_detectors_catch_chwd_and_cmdline() {
        let chwd = "MODULES+=(nvidia nvidia_modeset nvidia_uvm nvidia_drm)\n";
        assert!(parse_mkinitcpio_has_nvidia(chwd));
        assert!(!parse_mkinitcpio_has_nvidia("# MODULES=(nvidia)\nMODULES=()\n"));
        assert!(detect_gpu_unlock_active("quiet root=UUID=1 gpu_unlock.targets=0000:01:00.0"));
    }

    #[test]
    fn swapfile_sizing_adapts_for_tight_disks_and_blocks_full_disk() {
        const GIB: u64 = 1024 * 1024 * 1024;
        // Plenty of disk -> full 16 GiB
        assert_eq!(choose_swapfile_gib(16 * GIB, 35 * GIB).unwrap(), (16, false));
        // Tight disk (22 GiB free for 16 GiB RAM) -> compact 14 GiB keeping 8 GiB free
        assert_eq!(choose_swapfile_gib(16 * GIB, 22 * GIB).unwrap(), (14, true));
        // Too little disk (14 GiB free < 10 GiB min swap + 8 GiB margin) -> hard block + Suspender hint
        let err = choose_swapfile_gib(16 * GIB, 14 * GIB).unwrap_err();
        assert!(err.contains("Suspender (RAM, 0 GB em disco)"));
    }
}
