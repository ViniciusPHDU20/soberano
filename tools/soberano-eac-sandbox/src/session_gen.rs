use crate::model::{GpuVendor, ResolvedDialect, SandboxConfig};

/// Generates the isolated `launch-epic.sh` wrapper with GPU-vendor-specific
/// Vulkan/GL/VAAPI environment and strictly sandboxed XDG + shader caches.
pub fn generate_launch_epic_sh(cfg: &SandboxConfig) -> String {
    let home = cfg.sandbox_home();
    let home_str = home.to_string_lossy();

    let gpu_env = match cfg.gpu_vendor {
        GpuVendor::Nvidia => {
            "export LIBVA_DRIVER_NAME=nvidia\n\
             export __GLX_VENDOR_LIBRARY_NAME=nvidia\n\
             export NVD_BACKEND=direct\n\
             export __GL_SHADER_DISK_CACHE=1\n\
             export __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1\n\
             export __GL_SHADER_DISK_CACHE_SIZE=4294967296\n\
             export __GL_SHADER_DISK_CACHE_PATH=\"${HOME}/.cache/nvidia-shaders\"\n\
             export DXVK_STATE_CACHE=1\n\
             export DXVK_STATE_CACHE_PATH=\"${HOME}/.cache/dxvk\"\n\
             export VKD3D_SHADER_CACHE_PATH=\"${HOME}/.cache/vkd3d\"\n\
             export VKD3D_DISABLE_EXTENSIONS=\"VK_NV_low_latency2\"\n\
             export VKD3D_CONFIG=\"no_upload_hvv\"\n\
             mkdir -p \"${__GL_SHADER_DISK_CACHE_PATH}\" \"${DXVK_STATE_CACHE_PATH}\" \"${VKD3D_SHADER_CACHE_PATH}\""
        }
        GpuVendor::Amd => {
            "export LIBVA_DRIVER_NAME=radeonsi\n\
             export AMD_VULKAN_ICD=RADV\n\
             export MESA_SHADER_CACHE_DIR=\"${HOME}/.cache/mesa-shaders\"\n\
             mkdir -p \"${MESA_SHADER_CACHE_DIR}\""
        }
        GpuVendor::Intel => {
            "export LIBVA_DRIVER_NAME=iHD\n\
             export MESA_SHADER_CACHE_DIR=\"${HOME}/.cache/mesa-shaders\"\n\
             mkdir -p \"${MESA_SHADER_CACHE_DIR}\""
        }
        GpuVendor::Unknown => {
            "export MESA_SHADER_CACHE_DIR=\"${HOME}/.cache/mesa-shaders\"\n\
             mkdir -p \"${MESA_SHADER_CACHE_DIR}\""
        }
    };

    let mut prefixes = Vec::new();
    if cfg.enable_gamemode {
        prefixes.push("if command -v gamemoderun >/dev/null 2>&1; then CMD=(gamemoderun \"${CMD[@]}\"); fi");
    }
    if cfg.enable_mangohud {
        prefixes.push("if command -v mangohud >/dev/null 2>&1; then CMD=(mangohud \"${CMD[@]}\"); fi");
    }
    let prefix_block = if prefixes.is_empty() {
        String::new()
    } else {
        format!("{}\n", prefixes.join("\n"))
    };

    format!(
        "#!/usr/bin/env bash\n\
set -euo pipefail\n\
export HOME=\"{home_str}\"\n\
export XDG_CONFIG_HOME=\"${{HOME}}/.config\"\n\
export XDG_DATA_HOME=\"${{HOME}}/.local/share\"\n\
export XDG_CACHE_HOME=\"${{HOME}}/.cache\"\n\
export XDG_STATE_HOME=\"${{HOME}}/.local/state\"\n\
export XDG_DOWNLOAD_DIR=\"${{HOME}}/Downloads\"\n\
{gpu_env}\n\
mkdir -p \"${{XDG_CONFIG_HOME}}\" \"${{XDG_DATA_HOME}}\" \"${{XDG_CACHE_HOME}}\" \"${{XDG_STATE_HOME}}\" \"${{XDG_DOWNLOAD_DIR}}\"\n\
\n\
CMD=(\"${{HOME}}/EpicGamesLauncher.AppImage\" \"$@\")\n\
{prefix_block}exec \"${{CMD[@]}}\"\n"
    )
}

/// Generates the smart auto-exit session runner (`run-epic-session.sh`) used by
/// Hyprland autostart inside the isolated sandbox.
///
/// Launches Epic Games Launcher, waits a short grace window for self-updates or
/// Fortnite/Wine handoff, keeps monitoring any active game/Discord/terminal/HUD
/// processes belonging to the sandbox user, and cleanly exits Hyprland back to
/// the Greeter once everything closes (zero stuck black screen).
pub fn generate_session_runner_sh(cfg: &SandboxConfig) -> String {
    let home = cfg.sandbox_home();
    let home_str = home.to_string_lossy();
    format!(
        "#!/usr/bin/env bash\n\
set -u\n\
export HOME=\"{home_str}\"\n\
\n\
\"${{HOME}}/launch-epic.sh\" \"$@\" || true\n\
\n\
# Grace period for Epic launcher self-restart or Fortnite/Proton handoff\n\
sleep 2.5\n\
\n\
has_active_sandbox_work() {{\n\
    pgrep -u \"$(id -un)\" -f '[E]picGamesLauncher|[F]ortniteClient|[E]asyAntiCheat|[w]ineserver|[w]ine64|[w]ine|[p]roton|[d]iscord|[v]esktop|[w]ebcord|[k]itty|[a]lacritty|[f]oot|[g]hostty|[w]ezterm|[s]oberano-eac-sandbox' >/dev/null 2>&1\n\
}}\n\
\n\
while has_active_sandbox_work; do\n\
    sleep 1.5\n\
done\n\
\n\
# Extra confirmation window to guard against brief process handoffs\n\
sleep 1.0\n\
while has_active_sandbox_work; do\n\
    sleep 1.5\n\
done\n\
\n\
hyprctl dispatch 'hl.dsp.exit()' >/dev/null 2>&1 \\\n\
    || hyprctl dispatch exit >/dev/null 2>&1 \\\n\
    || {{ sid=\"${{XDG_SESSION_ID:-$(loginctl show-user \"$USER\" -p Display --value 2>/dev/null || true)}}\"; [ -n \"$sid\" ] && loginctl terminate-session \"$sid\"; }} \\\n\
    || true\n"
    )
}

/// Generates the isolated `launch-discord.sh` wrapper (kept inside sandbox XDG).
pub fn generate_launch_discord_sh(cfg: &SandboxConfig) -> String {
    let home = cfg.sandbox_home();
    let home_str = home.to_string_lossy();
    format!(
        "#!/usr/bin/env bash\n\
set -euo pipefail\n\
export HOME=\"{home_str}\"\n\
export XDG_CONFIG_HOME=\"${{HOME}}/.config\"\n\
export XDG_DATA_HOME=\"${{HOME}}/.local/share\"\n\
export XDG_CACHE_HOME=\"${{HOME}}/.cache\"\n\
export XDG_STATE_HOME=\"${{HOME}}/.local/state\"\n\
export ELECTRON_OZONE_PLATFORM_HINT=auto\n\
mkdir -p \"${{XDG_CONFIG_HOME}}\" \"${{XDG_CACHE_HOME}}\" \"${{XDG_STATE_HOME}}\"\n\
\n\
for bin in discord-phoenix discord vesktop webcord; do\n\
    if command -v \"$bin\" >/dev/null 2>&1; then\n\
        exec \"$bin\" \"$@\"\n\
    fi\n\
done\n\
echo \"Nenhum cliente Discord encontrado no sistema.\" >&2\n\
exit 1\n"
    )
}

/// Generates the standalone isolation verification script installed inside the sandbox HOME.
pub fn generate_verify_isolation_sh(cfg: &SandboxConfig) -> String {
    let admin_home = format!("/home/{}", cfg.admin_user);
    let mut targets = vec![
        admin_home.clone(),
        format!("{admin_home}/.ssh"),
        format!("{admin_home}/.gnupg"),
    ];
    if cfg.sandbox_parent != "/var/lib/soberano-eac" {
        targets.push(cfg.sandbox_parent.clone());
    }
    for t in &cfg.protected_targets {
        if !targets.contains(&t.path) {
            targets.push(t.path.clone());
        }
    }

    let mut checks = String::new();
    for t in &targets {
        let escaped = shell_single_quote(t);
        checks.push_str(&format!("[ -e {escaped} ] && {{ check_blocked {escaped} || fail=1; }}\n"));
    }

    let home_q = shell_single_quote(&cfg.sandbox_home().to_string_lossy());
    format!(
        "#!/usr/bin/env bash\n\
set -u\n\
echo \"=== Auditoria de Isolamento do usuário $(whoami) (HOME=$HOME) ===\"\n\
check_blocked() {{\n\
    local target=\"$1\"\n\
    if ls -A \"$target\" >/dev/null 2>&1; then\n\
        printf \"✗ VAZAMENTO: conseguiu ler %s\\n\" \"$target\"\n\
        return 1\n\
    else\n\
        printf \"✓ BLOQUEADO: %s (Permission denied)\\n\" \"$target\"\n\
        return 0\n\
    fi\n\
}}\n\
fail=0\n\
{checks}\
if sudo -n true >/dev/null 2>&1; then\n\
    echo \"✗ VAZAMENTO: usuário tem sudo sem senha\"\n\
    fail=1\n\
else\n\
    echo \"✓ SEM SUDO: grupos atuais = $(id -nG)\"\n\
fi\n\
echo \"Espaço livre na sandbox:\"\n\
df -h {home_q} | tail -n1\n\
echo \"Kernel atual: $(uname -r)\"\n\
[ \"$fail\" -eq 0 ] && echo \"=== ISOLAMENTO 100% VALIDADO ===\" || echo \"=== ATENÇÃO: VERIFIQUE AS FALHAS ACIMA ===\"\n\
exit \"$fail\"\n"
    )
}

/// Generates minimal `.bashrc` inside the sandbox HOME.
pub fn generate_bashrc(cfg: &SandboxConfig) -> String {
    let home = cfg.sandbox_home();
    let home_str = home.to_string_lossy();
    format!(
        "export HOME=\"{home_str}\"\n\
export PATH=\"/usr/local/bin:/usr/bin:/bin\"\n\
PS1='[{user}-sandbox \\W]\\$ '\n",
        user = cfg.sandbox_user
    )
}

/// Generates PipeWire low-latency clock drop-in (`48 kHz`, quantum `512`) matching
/// Soberano's host profile for clean Wine/Proton audio inside the isolated sandbox.
pub fn generate_pipewire_low_latency_conf() -> String {
    "context.properties = {\n\
    default.clock.rate          = 48000\n\
    default.clock.allowed-rates = [ 48000 96000 ]\n\
    default.clock.quantum       = 512\n\
    default.clock.min-quantum   = 64\n\
    default.clock.max-quantum   = 2048\n\
}\n"
    .to_string()
}

/// Generates fail-safe hardware-mode config for `soberano-audiod` inside the sandbox.
pub fn generate_audiod_config_toml() -> String {
    "[general]\n\
default_scene = \"default\"\n\
restore_last_scene = true\n\
autosave_scene = false\n\
default_sink_mode = \"hardware\"\n\
sample_rate = 48000\n\
\n\
[ui]\n\
window_width = 980\n\
window_height = 640\n"
        .to_string()
}

/// Generates a clean `soberano-audiod` runtime state seeded with the inherited physical sink
/// so re-applying never leaves `mix` or `last_hardware_sink` pinned to an old/wrong device.
pub fn generate_audiod_state_json(preferred_sink: Option<&str>) -> String {
    let sink_json = match preferred_sink.filter(|s| !s.trim().is_empty()) {
        Some(s) => format!("\"{}\"", lua_escape(s)),
        None => "null".to_string(),
    };
    format!(
        "{{\n\
  \"active_scene\": \"default\",\n\
  \"last_hardware_sink\": {sink_json},\n\
  \"channels\": {{\n\
    \"mix\": {{\n\
      \"volume\": 1.0,\n\
      \"mute\": false,\n\
      \"target\": \"auto\"\n\
    }}\n\
  }},\n\
  \"app_overrides\": {{}},\n\
  \"app_last_channel\": {{}}\n\
}}\n"
    )
}

/// Generates a user systemd unit for `soberano-audiod` inside the isolated sandbox so
/// systemd auto-restarts the daemon and the GUI's "Iniciar serviço" action works cleanly.
pub fn generate_audiod_systemd_unit(audio_daemon_cmd: &str) -> String {
    format!(
        "[Unit]\n\
Description=Soberano Native Audio Manager Daemon (Sandbox)\n\
After=pipewire.service pipewire-pulse.service wireplumber.service\n\
StartLimitIntervalSec=60\n\
StartLimitBurst=5\n\
\n\
[Service]\n\
Type=simple\n\
ExecStart={audio_daemon_cmd}\n\
Restart=on-failure\n\
RestartSec=2\n\
\n\
[Install]\n\
WantedBy=default.target\n"
    )
}

/// Generates WirePlumber 0.5+ settings + optional sink/source priority boost inherited from
/// the admin user's active output/input so monitor HDMI/DP outputs are never overridden by
/// USB microphone headphone jacks and fresh sinks start at 100% instead of 40% (`0.064`).
pub fn generate_wireplumber_audio_conf(
    preferred_sink: Option<&str>,
    preferred_source: Option<&str>,
) -> String {
    let mut rules = Vec::new();
    if let Some(sink) = preferred_sink.filter(|s| !s.trim().is_empty()) {
        let sink_esc = lua_escape(sink);
        rules.push(format!(
            "  {{\n\
    matches = [\n\
      {{\n\
        node.name = \"{sink_esc}\"\n\
      }}\n\
    ]\n\
    actions = {{\n\
      update-props = {{\n\
        priority.session = 2500\n\
        priority.driver  = 2500\n\
      }}\n\
    }}\n\
  }}"
        ));
    }
    if let Some(src) = preferred_source.filter(|s| !s.trim().is_empty()) {
        let src_esc = lua_escape(src);
        rules.push(format!(
            "  {{\n\
    matches = [\n\
      {{\n\
        node.name = \"{src_esc}\"\n\
      }}\n\
    ]\n\
    actions = {{\n\
      update-props = {{\n\
        priority.session = 2500\n\
        priority.driver  = 2500\n\
      }}\n\
    }}\n\
  }}"
        ));
    }
    let rules_block = if rules.is_empty() {
        String::new()
    } else {
        format!("\nmonitor.alsa.rules = [\n{}\n]\n", rules.join("\n"))
    };
    format!(
        "wireplumber.settings = {{\n\
  device.routes.default-sink-volume = 1.0\n\
  linking.follow-default-target = true\n\
}}\n{rules_block}"
    )
}

/// Generates deterministic audio bootstrap (`init-audio.sh`) eliminating the blind `sleep 0.4`
/// PipeWire startup race, waking `off` HDMI/DP GPU cards when needed, unmuting and raising
/// low initial volumes, migrating early streams, and syncing `soberano-audiod`.
pub fn generate_init_audio_sh(
    cfg: &SandboxConfig,
    audio_daemon_cmd: Option<&str>,
    preferred_sink: Option<&str>,
    preferred_source: Option<&str>,
) -> String {
    let home = cfg.sandbox_home();
    let home_str = home.to_string_lossy();
    let pref_sink = shell_single_quote(preferred_sink.unwrap_or(""));
    let pref_src = shell_single_quote(preferred_source.unwrap_or(""));
    let audiod_block = match audio_daemon_cmd {
        Some(cmd) => {
            let bin = cmd.split_whitespace().next().unwrap_or("/usr/local/bin/soberano-audiod");
            let bin_q = shell_single_quote(bin);
            let cmd_q = shell_single_quote(cmd);
            format!(
                "if [ -x {bin_q} ]; then\n\
    if ! systemctl --user is-active --quiet soberano-audiod.service 2>/dev/null; then\n\
        systemctl --user reset-failed soberano-audiod.service >/dev/null 2>&1 || true\n\
        if ! systemctl --user start soberano-audiod.service >/dev/null 2>&1; then\n\
            if ! pgrep -u \"$(id -un)\" -f {cmd_q} >/dev/null 2>&1; then\n\
                nohup {cmd} >/dev/null 2>&1 &\n\
            fi\n\
        fi\n\
    fi\n\
    sock=\"${{XDG_RUNTIME_DIR}}/soberano-audiod.sock\"\n\
    for _ in $(seq 1 15); do\n\
        [ -S \"${{sock}}\" ] && break\n\
        sleep 0.2\n\
    done\n\
    if [ -S \"${{sock}}\" ]; then\n\
        [ -n \"${{TARGET_SINK}}\" ] && {bin_q} default set-sink \"${{TARGET_SINK}}\" >/dev/null 2>&1 || true\n\
        [ -n \"${{TARGET_SRC}}\" ] && {bin_q} default set-source \"${{TARGET_SRC}}\" >/dev/null 2>&1 || true\n\
        {bin_q} channel set-target mix auto >/dev/null 2>&1 || true\n\
    fi\n\
fi\n"
            )
        }
        None => String::new(),
    };

    format!(
        "#!/usr/bin/env bash\n\
set -u\n\
export HOME=\"{home_str}\"\n\
export XDG_CONFIG_HOME=\"${{HOME}}/.config\"\n\
export XDG_DATA_HOME=\"${{HOME}}/.local/share\"\n\
export XDG_CACHE_HOME=\"${{HOME}}/.cache\"\n\
export XDG_STATE_HOME=\"${{HOME}}/.local/state\"\n\
export XDG_RUNTIME_DIR=\"${{XDG_RUNTIME_DIR:-/run/user/$(id -u)}}\"\n\
mkdir -p \"${{XDG_STATE_HOME}}\"\n\
\n\
RESET_VOL=false\n\
[ \"${{1:-}}\" = \"--reset\" ] && RESET_VOL=true\n\
PREF_SINK={pref_sink}\n\
PREF_SRC={pref_src}\n\
\n\
dbus-update-activation-environment --systemd --all >/dev/null 2>&1 || true\n\
systemctl --user daemon-reload >/dev/null 2>&1 || true\n\
systemctl --user start pipewire.service pipewire-pulse.service wireplumber.service >/dev/null 2>&1 || true\n\
\n\
for _ in $(seq 1 40); do\n\
    if pactl info >/dev/null 2>&1 && pactl list short cards 2>/dev/null | grep -q 'alsa_card\\.'; then\n\
        break\n\
    fi\n\
    sleep 0.25\n\
done\n\
\n\
find_avail_hdmi_profile() {{\n\
    local card=\"$1\"\n\
    pactl list cards 2>/dev/null | awk -v target=\"$card\" '\n\
        /^[[:space:]]*Name:[[:space:]]*/ {{ in_card = ($2 == target); in_prof = 0; next }}\n\
        in_card && /^[[:space:]]*Profiles:/ {{ in_prof = 1; next }}\n\
        in_card && in_prof && /^[[:space:]]*Active Profile:/ {{ in_prof = 0; next }}\n\
        in_card && in_prof && /output:hdmi-stereo/ && /available: yes/ {{\n\
            sub(/^[[:space:]]+/, \"\", $0)\n\
            split($0, a, \": \")\n\
            print a[1]\n\
            exit\n\
        }}\n\
    '\n\
}}\n\
\n\
if [[ \"${{PREF_SINK}}\" == *hdmi* ]]; then\n\
    while read -r _idx card _rest; do\n\
        [[ \"${{card:-}}\" == alsa_card.pci-* ]] || continue\n\
        avail_prof=\"$(find_avail_hdmi_profile \"${{card}}\")\"\n\
        if [ -n \"${{avail_prof:-}}\" ]; then\n\
            pactl set-card-profile \"${{card}}\" \"${{avail_prof}}\" >/dev/null 2>&1 || true\n\
            break\n\
        fi\n\
    done < <(pactl list short cards 2>/dev/null || true)\n\
fi\n\
\n\
TARGET_SINK=\"\"\n\
for _ in $(seq 1 15); do\n\
    if [ -n \"${{PREF_SINK}}\" ] && pactl list short sinks 2>/dev/null | awk '{{print $2}}' | grep -qx \"${{PREF_SINK}}\"; then\n\
        TARGET_SINK=\"${{PREF_SINK}}\"\n\
        break\n\
    fi\n\
    if [[ \"${{PREF_SINK}}\" == *hdmi* ]]; then\n\
        TARGET_SINK=\"$(pactl list short sinks 2>/dev/null | awk '$2 ~ /^alsa_output\\..*hdmi/ {{print $2; exit}}')\"\n\
        [ -n \"${{TARGET_SINK}}\" ] && break\n\
    elif [ -z \"${{PREF_SINK}}\" ]; then\n\
        TARGET_SINK=\"$(pactl get-default-sink 2>/dev/null || true)\"\n\
        [ -n \"${{TARGET_SINK}}\" ] && break\n\
    fi\n\
    sleep 0.2\n\
done\n\
[ -n \"${{TARGET_SINK}}\" ] || TARGET_SINK=\"$(pactl get-default-sink 2>/dev/null || true)\"\n\
\n\
if [ -n \"${{TARGET_SINK}}\" ]; then\n\
    pactl set-sink-mute \"${{TARGET_SINK}}\" 0 >/dev/null 2>&1 || true\n\
    cur_vol=\"$(pactl get-sink-volume \"${{TARGET_SINK}}\" 2>/dev/null | grep -oE '[0-9]+%' | head -n1 | tr -d '%' || echo 0)\"\n\
    want_vol=100\n\
    [[ \"${{TARGET_SINK}}\" == *hdmi* ]] && want_vol=125\n\
    if [ \"${{RESET_VOL}}\" = true ] || [ \"${{cur_vol:-0}}\" -lt 85 ]; then\n\
        pactl set-sink-volume \"${{TARGET_SINK}}\" \"${{want_vol}}%\" >/dev/null 2>&1 || true\n\
    fi\n\
    pactl set-default-sink \"${{TARGET_SINK}}\" >/dev/null 2>&1 || true\n\
    while read -r idx _rest; do\n\
        [ -n \"${{idx:-}}\" ] && pactl move-sink-input \"${{idx}}\" \"${{TARGET_SINK}}\" >/dev/null 2>&1 || true\n\
    done < <(pactl list short sink-inputs 2>/dev/null || true)\n\
fi\n\
\n\
TARGET_SRC=\"\"\n\
if [ -n \"${{PREF_SRC}}\" ] && pactl list short sources 2>/dev/null | awk '{{print $2}}' | grep -qx \"${{PREF_SRC}}\"; then\n\
    TARGET_SRC=\"${{PREF_SRC}}\"\n\
fi\n\
if [ -n \"${{TARGET_SRC}}\" ]; then\n\
    pactl set-source-mute \"${{TARGET_SRC}}\" 0 >/dev/null 2>&1 || true\n\
    pactl set-source-volume \"${{TARGET_SRC}}\" 100% >/dev/null 2>&1 || true\n\
    pactl set-default-source \"${{TARGET_SRC}}\" >/dev/null 2>&1 || true\n\
fi\n\
\n\
{audiod_block}"
    )
}

/// Generates either Native Lua (`hyprland.lua`, Hyprland >= 0.55) or legacy (`hyprland.conf`).
pub fn generate_hyprland_session(
    cfg: &SandboxConfig,
    dialect: ResolvedDialect,
    polkit_cmd: Option<&str>,
    audio_daemon_cmd: Option<&str>,
    audio_gui_cmd: Option<&str>,
    hud_keys_cmd: Option<&str>,
    terminal_bin: &str,
) -> (&'static str, String) {
    match dialect {
        ResolvedDialect::Lua => (
            "hyprland.lua",
            generate_hyprland_lua(
                cfg,
                polkit_cmd,
                audio_daemon_cmd,
                audio_gui_cmd,
                hud_keys_cmd,
                terminal_bin,
            ),
        ),
        ResolvedDialect::LegacyConf => (
            "hyprland.conf",
            generate_hyprland_conf(
                cfg,
                polkit_cmd,
                audio_daemon_cmd,
                audio_gui_cmd,
                hud_keys_cmd,
                terminal_bin,
            ),
        ),
    }
}

fn generate_hyprland_lua(
    cfg: &SandboxConfig,
    polkit_cmd: Option<&str>,
    audio_daemon_cmd: Option<&str>,
    audio_gui_cmd: Option<&str>,
    hud_keys_cmd: Option<&str>,
    terminal_bin: &str,
) -> String {
    let home = cfg.sandbox_home();
    let home_str = home.to_string_lossy();
    let vrr_num = if cfg.enable_vrr { 1 } else { 0 };
    let tearing_bool = if cfg.allow_tearing { "true" } else { "false" };

    let primary_monitor = if !cfg.monitor_name.is_empty() {
        format!(
            "hl.monitor({{\n\
    output   = \"{output}\",\n\
    mode     = \"{mode}\",\n\
    position = \"0x0\",\n\
    scale    = \"{scale}\",\n\
    vrr      = {vrr_num},\n\
}})\n\n",
            output = cfg.monitor_name,
            mode = if cfg.monitor_mode.is_empty() {
                "preferred"
            } else {
                &cfg.monitor_mode
            },
            scale = if cfg.monitor_scale.is_empty() {
                "1"
            } else {
                &cfg.monitor_scale
            },
        )
    } else {
        String::new()
    };

    let gpu_env_lua = match cfg.gpu_vendor {
        GpuVendor::Nvidia => {
            "hl.env(\"LIBVA_DRIVER_NAME\", \"nvidia\")\n\
hl.env(\"__GLX_VENDOR_LIBRARY_NAME\", \"nvidia\")\n\
hl.env(\"NVD_BACKEND\", \"direct\")\n"
        }
        GpuVendor::Amd => {
            "hl.env(\"LIBVA_DRIVER_NAME\", \"radeonsi\")\n\
hl.env(\"AMD_VULKAN_ICD\", \"RADV\")\n"
        }
        GpuVendor::Intel => "hl.env(\"LIBVA_DRIVER_NAME\", \"iHD\")\n",
        GpuVendor::Unknown => "",
    };

    let cursor_block = if cfg.gpu_vendor == GpuVendor::Nvidia {
        "    cursor = {\n        no_hardware_cursors = 2,\n    },\n"
    } else {
        ""
    };

    let _ = audio_daemon_cmd;
    let pipewire_cmd = format!("{home_str}/init-audio.sh");

    let polkit_line = match (cfg.enable_polkit_agent, polkit_cmd) {
        (true, Some(cmd)) => format!("    hl.exec_cmd(\"{}\")\n", lua_escape(cmd)),
        _ => String::new(),
    };

    let discord_bind = if cfg.enable_discord {
        format!(
            "hl.bind(mod .. \" + D\",           hl.dsp.exec_cmd(\"{home_str}/launch-discord.sh\"))\n"
        )
    } else {
        String::new()
    };

    let audio_bind = match (cfg.enable_audio_manager, audio_gui_cmd) {
        (true, Some(cmd)) => format!(
            "hl.bind(mod .. \" + O\",           hl.dsp.exec_cmd(\"{}\"))\n\
hl.bind(mod .. \" + ALT + O\",     hl.dsp.exec_cmd(\"{}\"))\n\
hl.bind(mod .. \" + SHIFT + O\",   hl.dsp.exec_cmd(\"{home_str}/init-audio.sh --reset\"))\n",
            lua_escape(cmd),
            lua_escape(cmd),
        ),
        _ => format!(
            "hl.bind(mod .. \" + SHIFT + O\",   hl.dsp.exec_cmd(\"{home_str}/init-audio.sh --reset\"))\n"
        ),
    };

    let hud_bind = match hud_keys_cmd {
        Some(cmd) => {
            let esc = lua_escape(cmd);
            format!(
                "hl.bind(mod .. \" + K\",           hl.dsp.exec_cmd(\"{esc}\"))\n\
hl.bind(mod .. \" + H\",           hl.dsp.exec_cmd(\"{esc}\"))\n\
hl.bind(mod .. \" + F1\",          hl.dsp.exec_cmd(\"{esc}\"))\n"
            )
        }
        None => String::new(),
    };

    format!(
        "-- Soberano EAC Sandbox — Sessão Hyprland Mínima e Isolada ({user})\n\
-- Zero barra, zero animações, zero blur, latência bare-metal (Hyprland Native Lua)\n\
\n\
{primary_monitor}hl.monitor({{\n\
    output   = \"\",\n\
    mode     = \"preferred\",\n\
    position = \"auto\",\n\
    scale    = \"1\",\n\
}})\n\
\n\
hl.env(\"XDG_CURRENT_DESKTOP\", \"Hyprland\")\n\
hl.env(\"XDG_SESSION_TYPE\", \"wayland\")\n\
hl.env(\"XDG_SESSION_DESKTOP\", \"Hyprland\")\n\
{gpu_env_lua}hl.env(\"XCURSOR_SIZE\", \"24\")\n\
\n\
hl.config({{\n\
    input = {{\n\
        kb_layout = \"{kb}\",\n\
        accel_profile = \"flat\",\n\
        sensitivity = 0.0,\n\
        repeat_delay = 220,\n\
        repeat_rate = 45,\n\
        follow_mouse = 1,\n\
    }},\n\
    general = {{\n\
        gaps_in = 0,\n\
        gaps_out = 0,\n\
        border_size = 1,\n\
        allow_tearing = {tearing_bool},\n\
        col = {{\n\
            active_border = 0xff5865f2,\n\
            inactive_border = 0xff202225,\n\
        }},\n\
    }},\n\
    decoration = {{\n\
        rounding = 0,\n\
        blur = {{\n\
            enabled = false,\n\
        }},\n\
        shadow = {{\n\
            enabled = false,\n\
        }},\n\
    }},\n\
    animations = {{\n\
        enabled = false,\n\
    }},\n\
{cursor_block}    misc = {{\n\
        disable_hyprland_logo = true,\n\
        disable_splash_rendering = true,\n\
        disable_watchdog_warning = true,\n\
        disable_xdg_env_checks = true,\n\
        force_default_wallpaper = 0,\n\
        background_color = 0x000000,\n\
        vrr = {vrr_num},\n\
    }},\n\
    ecosystem = {{\n\
        no_update_news = true,\n\
        no_donation_nag = true,\n\
    }},\n\
}})\n\
\n\
-- Autostart estrito: D-Bus, PipeWire, Polkit e Runner Auto-Exit do Epic AppImage\n\
hl.on(\"hyprland.start\", function()\n\
    hl.exec_cmd(\"{pw}\")\n\
{polkit_line}    hl.exec_cmd(\"{home_str}/run-epic-session.sh\")\n\
end)\n\
\n\
-- Atalhos essenciais da sessão isolada (Super+K abre o painel de atalhos e ações rápidas)\n\
local mod = \"SUPER\"\n\
hl.bind(mod .. \" + Return\",      hl.dsp.exec_cmd(\"{term}\"))\n\
hl.bind(mod .. \" + E\",           hl.dsp.exec_cmd(\"{home_str}/launch-epic.sh\"))\n\
{discord_bind}{audio_bind}{hud_bind}hl.bind(mod .. \" + Q\",           hl.dsp.window.close())\n\
hl.bind(mod .. \" + Space\",       hl.dsp.window.float({{ action = \"toggle\" }}))\n\
hl.bind(mod .. \" + F\",           hl.dsp.window.fullscreen())\n\
hl.bind(mod .. \" + SHIFT + Q\",   hl.dsp.exit())\n\
hl.bind(mod .. \" + CONTROL + R\", hl.dsp.exec_cmd(\"systemctl reboot\"))\n\
\n\
-- Workspaces 1..4 (1=Jogo, 2=Discord, 3=Áudio, 4=Terminal)\n\
for i = 1, 4 do\n\
    local code = \"code:\" .. (9 + i)\n\
    hl.bind(mod .. \" + \" .. code,           hl.dsp.focus({{ workspace = i }}))\n\
    hl.bind(mod .. \" + SHIFT + \" .. code,   hl.dsp.window.move({{ workspace = i }}))\n\
end\n\
\n\
-- Áudio PipeWire direto (teclas de mídia + atalhos para teclado 60%)\n\
hl.bind(\"XF86AudioRaiseVolume\", hl.dsp.exec_cmd(\"bash -c 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+'\"), {{ locked = true, repeating = true }})\n\
hl.bind(\"XF86AudioLowerVolume\", hl.dsp.exec_cmd(\"wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-\"),        {{ locked = true, repeating = true }})\n\
hl.bind(\"XF86AudioMute\",        hl.dsp.exec_cmd(\"wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle\"),       {{ locked = true }})\n\
hl.bind(\"XF86AudioMicMute\",     hl.dsp.exec_cmd(\"wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle\"),     {{ locked = true }})\n\
hl.bind(mod .. \" + equal\",      hl.dsp.exec_cmd(\"bash -c 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+'\"), {{ locked = true, repeating = true }})\n\
hl.bind(mod .. \" + minus\",      hl.dsp.exec_cmd(\"wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-\"),        {{ locked = true, repeating = true }})\n\
hl.bind(mod .. \" + M\",          hl.dsp.exec_cmd(\"wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle\"),       {{ locked = true }})\n\
hl.bind(mod .. \" + SHIFT + M\",  hl.dsp.exec_cmd(\"wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle\"),     {{ locked = true }})\n\
\n\
-- Mouse: mover/redimensionar janelas flutuantes\n\
hl.bind(mod .. \" + mouse:272\", hl.dsp.window.drag())\n\
hl.bind(mod .. \" + mouse:273\", hl.dsp.window.resize())\n",
        user = cfg.sandbox_user,
        kb = cfg.kb_layout,
        pw = lua_escape(&pipewire_cmd),
        term = lua_escape(terminal_bin),
    )
}

fn generate_hyprland_conf(
    cfg: &SandboxConfig,
    polkit_cmd: Option<&str>,
    audio_daemon_cmd: Option<&str>,
    audio_gui_cmd: Option<&str>,
    hud_keys_cmd: Option<&str>,
    terminal_bin: &str,
) -> String {
    let home = cfg.sandbox_home();
    let home_str = home.to_string_lossy();
    let vrr_num = if cfg.enable_vrr { 1 } else { 0 };
    let tearing_bool = if cfg.allow_tearing { "true" } else { "false" };

    let monitor_line = if !cfg.monitor_name.is_empty() {
        format!(
            "monitor = {}, {}, 0x0, {}\nmonitor = , preferred, auto, 1\n",
            cfg.monitor_name,
            if cfg.monitor_mode.is_empty() {
                "preferred"
            } else {
                &cfg.monitor_mode
            },
            if cfg.monitor_scale.is_empty() {
                "1"
            } else {
                &cfg.monitor_scale
            },
        )
    } else {
        "monitor = , preferred, auto, 1\n".to_string()
    };

    let gpu_env = match cfg.gpu_vendor {
        GpuVendor::Nvidia => {
            "env = LIBVA_DRIVER_NAME,nvidia\n\
env = __GLX_VENDOR_LIBRARY_NAME,nvidia\n\
env = NVD_BACKEND,direct\n"
        }
        GpuVendor::Amd => {
            "env = LIBVA_DRIVER_NAME,radeonsi\n\
env = AMD_VULKAN_ICD,RADV\n"
        }
        GpuVendor::Intel => "env = LIBVA_DRIVER_NAME,iHD\n",
        GpuVendor::Unknown => "",
    };

    let _ = audio_daemon_cmd;
    let pipewire_cmd = format!("{home_str}/init-audio.sh");

    let polkit_line = match (cfg.enable_polkit_agent, polkit_cmd) {
        (true, Some(cmd)) => format!("exec-once = {cmd}\n"),
        _ => String::new(),
    };
    let discord_bind = if cfg.enable_discord {
        format!("bind = SUPER, D, exec, {home_str}/launch-discord.sh\n")
    } else {
        String::new()
    };
    let audio_bind = match (cfg.enable_audio_manager, audio_gui_cmd) {
        (true, Some(cmd)) => format!(
            "bind = SUPER, O, exec, {cmd}\n\
bind = SUPER ALT, O, exec, {cmd}\n\
bind = SUPER SHIFT, O, exec, {home_str}/init-audio.sh --reset\n"
        ),
        _ => format!("bind = SUPER SHIFT, O, exec, {home_str}/init-audio.sh --reset\n"),
    };
    let hud_bind = match hud_keys_cmd {
        Some(cmd) => format!(
            "bind = SUPER, K, exec, {cmd}\n\
bind = SUPER, H, exec, {cmd}\n\
bind = SUPER, F1, exec, {cmd}\n"
        ),
        None => String::new(),
    };

    format!(
        "# Soberano EAC Sandbox — Sessão Hyprland Legada ({user})\n\
{monitor_line}\
env = XDG_CURRENT_DESKTOP,Hyprland\n\
env = XDG_SESSION_TYPE,wayland\n\
env = XDG_SESSION_DESKTOP,Hyprland\n\
{gpu_env}env = XCURSOR_SIZE,24\n\
\n\
input {{\n\
    kb_layout = {kb}\n\
    accel_profile = flat\n\
    sensitivity = 0.0\n\
    follow_mouse = 1\n\
}}\n\
general {{\n\
    gaps_in = 0\n\
    gaps_out = 0\n\
    border_size = 1\n\
    allow_tearing = {tearing_bool}\n\
}}\n\
decoration {{\n\
    rounding = 0\n\
    blur {{ enabled = false }}\n\
    shadow {{ enabled = false }}\n\
}}\n\
animations {{ enabled = false }}\n\
misc {{\n\
    disable_hyprland_logo = true\n\
    disable_splash_rendering = true\n\
    force_default_wallpaper = 0\n\
    background_color = 0x000000\n\
    vrr = {vrr_num}\n\
}}\n\
\n\
exec-once = {pipewire_cmd}\n\
{polkit_line}exec-once = {home_str}/run-epic-session.sh\n\
\n\
bind = SUPER, Return, exec, {terminal_bin}\n\
bind = SUPER, E, exec, {home_str}/launch-epic.sh\n\
{discord_bind}{audio_bind}{hud_bind}bind = SUPER, Q, killactive\n\
bind = SUPER, Space, togglefloating\n\
bind = SUPER, F, fullscreen\n\
bind = SUPER SHIFT, Q, exit\n\
bind = SUPER CONTROL, R, exec, systemctl reboot\n\
bind = SUPER, 1, workspace, 1\n\
bind = SUPER, 2, workspace, 2\n\
bind = SUPER, 3, workspace, 3\n\
bind = SUPER, 4, workspace, 4\n\
bind = SUPER SHIFT, 1, movetoworkspace, 1\n\
bind = SUPER SHIFT, 2, movetoworkspace, 2\n\
bind = SUPER SHIFT, 3, movetoworkspace, 3\n\
bind = SUPER SHIFT, 4, movetoworkspace, 4\n\
bindle = , XF86AudioRaiseVolume, exec, bash -c 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+'\n\
bindle = , XF86AudioLowerVolume, exec, wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-\n\
bindl = , XF86AudioMute, exec, wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle\n\
bindl = , XF86AudioMicMute, exec, wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle\n\
bindle = SUPER, equal, exec, bash -c 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+'\n\
bindle = SUPER, minus, exec, wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-\n\
bindl = SUPER, M, exec, wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle\n\
bindl = SUPER SHIFT, M, exec, wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle\n\
bindm = SUPER, mouse:272, movewindow\n\
bindm = SUPER, mouse:273, resizewindow\n",
        user = cfg.sandbox_user,
        kb = cfg.kb_layout,
    )
}

fn lua_escape(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn shell_single_quote(raw: &str) -> String {
    format!("'{}'", raw.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{HyprlandDialect, ProtectedTarget};

    fn sample_cfg(vendor: GpuVendor) -> SandboxConfig {
        SandboxConfig {
            admin_user: "alice".into(),
            sandbox_user: "epicbox".into(),
            sandbox_parent: "/mnt/ssd".into(),
            appimage_source: String::new(),
            protected_targets: vec![ProtectedTarget {
                path: "/mnt/nvme-data".into(),
                fstype: "ext4".into(),
                lock_ntfs_fstab: false,
            }],
            gpu_vendor: vendor,
            monitor_name: "DP-1".into(),
            monitor_mode: "2560x1440@165.00".into(),
            monitor_scale: "1".into(),
            allow_tearing: true,
            enable_vrr: false,
            kb_layout: "us".into(),
            hyprland_dialect: HyprlandDialect::Auto,
            enable_gamemode: true,
            enable_mangohud: false,
            enable_audio_manager: true,
            enable_discord: true,
            enable_polkit_agent: true,
            soberano_scripts_dir: "/home/alice/dotfiles/scripts".into(),
        }
    }

    #[test]
    fn generates_vendor_specific_epic_wrapper() {
        let nv = generate_launch_epic_sh(&sample_cfg(GpuVendor::Nvidia));
        assert!(nv.contains("LIBVA_DRIVER_NAME=nvidia"));
        assert!(nv.contains("gamemoderun"));
        assert!(!nv.contains("AMD_VULKAN_ICD"));

        let amd = generate_launch_epic_sh(&sample_cfg(GpuVendor::Amd));
        assert!(amd.contains("AMD_VULKAN_ICD=RADV"));
        assert!(amd.contains("LIBVA_DRIVER_NAME=radeonsi"));
        assert!(!amd.contains("NVD_BACKEND=direct"));
    }

    #[test]
    fn generates_smart_auto_exit_runner() {
        let runner = generate_session_runner_sh(&sample_cfg(GpuVendor::Nvidia));
        assert!(runner.contains("launch-epic.sh"));
        assert!(runner.contains("hl.dsp.exit()"));
        assert!(runner.contains("pgrep -u"));
        assert!(runner.contains("[F]ortniteClient"));
    }

    #[test]
    fn generates_lua_and_legacy_hyprland_configs() {
        let cfg = sample_cfg(GpuVendor::Amd);
        let (name, lua) = generate_hyprland_session(
            &cfg,
            ResolvedDialect::Lua,
            Some("/usr/local/bin/soberano-polkitd"),
            Some("/usr/local/bin/soberano-audiod daemon"),
            Some("/usr/local/bin/soberano-audiod-rs gui"),
            Some("/usr/local/bin/soberano-eac-sandbox --hud-keys"),
            "kitty",
        );
        assert_eq!(name, "hyprland.lua");
        assert!(lua.contains("hl.monitor({"));
        assert!(lua.contains("disable_watchdog_warning = true"));
        assert!(lua.contains("AMD_VULKAN_ICD"));
        assert!(lua.contains("run-epic-session.sh"));
        assert!(lua.contains("init-audio.sh"));
        assert!(lua.contains("mod .. \" + equal\""));
        assert!(lua.contains("hl.dsp.exit()"));
        assert!(lua.contains("--hud-keys"));
        assert!(!lua.contains("no_hardware_cursors"));

        let (name_c, conf) = generate_hyprland_session(
            &cfg,
            ResolvedDialect::LegacyConf,
            Some("/usr/lib/hyprpolkitagent/hyprpolkitagent"),
            None,
            Some("pavucontrol"),
            Some("/usr/local/bin/soberano-eac-sandbox --hud-keys"),
            "alacritty",
        );
        assert_eq!(name_c, "hyprland.conf");
        assert!(conf.contains("monitor = DP-1, 2560x1440@165.00"));
        assert!(conf.contains("exec-once = /usr/lib/hyprpolkitagent/hyprpolkitagent"));
        assert!(conf.contains("run-epic-session.sh"));
        assert!(conf.contains("init-audio.sh"));
        assert!(conf.contains("bind = SUPER, K, exec"));
    }

    #[test]
    fn generates_audio_bootstrap_and_wireplumber_rules() {
        let cfg = sample_cfg(GpuVendor::Nvidia);
        let init = generate_init_audio_sh(
            &cfg,
            Some("/usr/local/bin/soberano-audiod daemon"),
            Some("alsa_output.pci-0000_01_00.1.hdmi-stereo"),
            Some("alsa_input.usb-3142_fifine_Microphone-00.analog-stereo"),
        );
        assert!(init.contains("alsa_output.pci-0000_01_00.1.hdmi-stereo"));
        assert!(init.contains("find_avail_hdmi_profile"));
        assert!(init.contains("move-sink-input"));
        assert!(init.contains("soberano-audiod.service"));

        let wp = generate_wireplumber_audio_conf(
            Some("alsa_output.pci-0000_01_00.1.hdmi-stereo"),
            Some("alsa_input.usb-3142_fifine_Microphone-00.analog-stereo"),
        );
        assert!(wp.contains("device.routes.default-sink-volume = 1.0"));
        assert!(wp.contains("priority.session = 2500"));

        let unit = generate_audiod_systemd_unit("/usr/local/bin/soberano-audiod daemon");
        assert!(unit.contains("ExecStart=/usr/local/bin/soberano-audiod daemon"));
        assert!(unit.contains("Restart=on-failure"));

        let pw_conf = generate_pipewire_low_latency_conf();
        assert!(pw_conf.contains("default.clock.rate          = 48000"));
        assert!(pw_conf.contains("default.clock.quantum       = 512"));

        let audio_cfg = generate_audiod_config_toml();
        assert!(audio_cfg.contains("default_sink_mode = \"hardware\""));

        let audio_st = generate_audiod_state_json(Some("alsa_output.pci-0000_01_00.1.hdmi-stereo"));
        assert!(audio_st.contains("\"last_hardware_sink\": \"alsa_output.pci-0000_01_00.1.hdmi-stereo\""));
        assert!(audio_st.contains("\"target\": \"auto\""));
    }

    #[test]
    fn verify_script_checks_all_protected_paths() {
        let script = generate_verify_isolation_sh(&sample_cfg(GpuVendor::Nvidia));
        assert!(script.contains("'/home/alice'"));
        assert!(script.contains("'/mnt/ssd'"));
        assert!(script.contains("'/mnt/nvme-data'"));
    }
}
