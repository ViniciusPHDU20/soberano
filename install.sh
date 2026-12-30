#!/usr/bin/env bash
# ==============================================================================
# Soberano (Desktop Wayland em Rust) — Installer & Hardware Prober
# Architected for Arch Linux / CachyOS (Minimal TTY or Post-Installation)
# Inspired by Sovereign Gentoo Install (dialog TUI + Auto-Prober)
# Stack: Hyprland (Native Lua) + Wayle (Rust) + 24 Native Rust Tools + awww + PipeWire
# ==============================================================================
set -euo pipefail

BACKTITLE="Soberano v2.9 — Ecossistema Desktop Wayland em Rust (Arch Linux & CachyOS)"

# Colors for CLI fallback
C_RESET="\033[0m"
C_BOLD="\033[1m"
C_GREEN="\033[1;32m"
C_BLUE="\033[1;34m"
C_YELLOW="\033[1;33m"
C_RED="\033[1;31m"
C_CYAN="\033[1;36m"

info()    { printf "${C_BLUE}::${C_RESET} ${C_BOLD}%s${C_RESET}\n" "$*"; }
success() { printf "${C_GREEN}✓${C_RESET} ${C_BOLD}%s${C_RESET}\n" "$*"; }
warn()    { printf "${C_YELLOW}⚠${C_RESET} %s\n" "$*"; }
error()   { printf "${C_RED}✗${C_RESET} ${C_BOLD}%s${C_RESET}\n" "$*"; exit 1; }

# Helper to visually center text inside a dialog box
center_dialog_line() {
    local text="$1"
    local width="${2:-70}"
    local clean
    clean=$(printf "%b" "$text" | sed -E 's/\\Z[bB0-7nr]//g')
    local len=${#clean}
    local pad=$(( (width - len) / 2 ))
    [ "$pad" -lt 0 ] && pad=0
    local nbsp
    nbsp=$(printf "\xc2\xa0")
    local spaces=""
    for ((i=0; i<pad; i++)); do
        spaces="${spaces}${nbsp}"
    done
    printf "%s%s" "$spaces" "$text"
}

# 1. Safety Checks
if [ "$EUID" -eq 0 ]; then
    error "Este instalador NÃO deve ser executado diretamente como root. Execute como seu usuário normal com permissões sudo."
fi

DOTFILES_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"

# Check dry-run / test mode & options
DRY_RUN=false
CLI_LIVEWALLPAPER=""
CLI_SOBERANO_STEAM=""
CLI_EAC_SANDBOX=""
CLI_PROFILE=""
CLI_BUILD_MODE=""
CLI_CLEAN_CACHYOS=false
CLI_ENABLE_HIBERNATE=false
INTERACTIVE=true
[ ! -t 0 ] && INTERACTIVE=false

for arg in "$@"; do
    case "$arg" in
        -h|--help)
            cat <<EOF
Soberano — Desktop Wayland em Rust (Installer)
Usage: ./install.sh [OPTIONS]
  --minimal                 Perfil enxuto (núcleo Hyprland + soberano-bar-rs + suíte Rust nativa)
  --full                    Perfil completo (padrão)
  --binary                  Pré-compilado rápido (pacotes repo/AUR + suíte Rust portátil)
  --partial, --hybrid       Parcial / Híbrido (pacotes binários + compila suíte Rust na CPU)
  --source                  Compilação máxima (núcleo ABS/PKGBUILD, AUR e suíte Rust na CPU)
  --live / --no-live        Ativar ou desativar Wallpaper Engine
  --with-soberano-steam     Ativar cliente nativo Soberano Steam (opcional, 0% CEF)
  --no-soberano-steam       Não ativar Soberano Steam no menu (salvo em features.conf)
  --with-eac-sandbox        Ativar Soberano EAC Sandbox (opcional • Epic Games AppImage + EAC v2)
  --no-eac-sandbox          Não ativar Soberano EAC Sandbox (padrão; nunca pergunta novamente)
  --enable-hibernate        Configurar hibernação em disco segura (swap/bootloader/NVIDIA)
  --clean-cachyos           Remover apps GUI redundantes do CachyOS (preserva base/kernel)
  --auto, -y                Instalação não interativa com padrões detectados
  --dry-run, --test         Simular tudo sem alterar pacotes ou arquivos
EOF
            exit 0
            ;;
        --dry-run|--test|-t)
            DRY_RUN=true
            ;;
        --auto|-y|--non-interactive)
            INTERACTIVE=false
            ;;
        --no-wallpaper-engine|--no-live)
            CLI_LIVEWALLPAPER="off"
            ;;
        --with-wallpaper-engine|--live)
            CLI_LIVEWALLPAPER="on"
            ;;
        --with-soberano-steam)
            CLI_SOBERANO_STEAM="on"
            ;;
        --no-soberano-steam)
            CLI_SOBERANO_STEAM="off"
            ;;
        --with-eac-sandbox)
            CLI_EAC_SANDBOX="on"
            ;;
        --no-eac-sandbox)
            CLI_EAC_SANDBOX="off"
            ;;
        --minimal)
            CLI_PROFILE="minimal"
            ;;
        --full)
            CLI_PROFILE="full"
            ;;
        --source|--compile-all)
            CLI_BUILD_MODE="source"
            ;;
        --partial|--hybrid)
            CLI_BUILD_MODE="partial"
            ;;
        --binary|--bin)
            CLI_BUILD_MODE="binary"
            ;;
        --enable-hibernate)
            CLI_ENABLE_HIBERNATE=true
            ;;
        --clean-cachyos)
            CLI_CLEAN_CACHYOS=true
            ;;
    esac
done

build_mode_label() {
    case "${1:-binary}" in
        source)  echo "Compilação Máxima (ABS/Source + AUR + suíte Rust na CPU)" ;;
        partial) echo "Parcial / Híbrido (pacotes binários + suíte Rust na CPU)" ;;
        *)       echo "Pré-compilado (pacotes repo/AUR + suíte Rust portátil)" ;;
    esac
}

if [ "$DRY_RUN" = true ]; then
    BACKTITLE="Soberano v2.9 — Modo de Simulação / Teste (Dry-Run)"
    info "${C_YELLOW}MODO DE SIMULAÇÃO ATIVO (--dry-run): Nenhum pacote ou arquivo será alterado.${C_RESET}"
else
    # Ensure sudo credentials
    info "Verificando privilégios sudo..."
    sudo -v
    # Keep sudo alive without holding stdout/stderr open over SSH
    while true; do sudo -n true; sleep 60; kill -0 "$$" || exit; done </dev/null >/dev/null 2>&1 &
    SUDO_KEEPALIVE_PID=$!
fi

# Fallback de terminfo para SSH de terminais modernos (ex: xterm-kitty) em Arch mínimo
if [ -n "${TERM:-}" ] && command -v infocmp >/dev/null 2>&1; then
    if ! infocmp "$TERM" >/dev/null 2>&1; then
        export TERM=xterm-256color
    fi
fi

# Ensure dialog & pciutils are available before UI (if sudo available and not dry-run)
if [ "$DRY_RUN" = false ]; then
    if ! command -v dialog >/dev/null 2>&1 || ! command -v lspci >/dev/null 2>&1; then
        info "Instalando pré-requisitos para a interface (dialog, pciutils)..."
        sudo pacman -S --needed --noconfirm dialog pciutils >/dev/null 2>&1 || true
    fi
fi

# 2. Hardware Detection Engine (Multi-CPU / Multi-Arch / Multi-Distro)
info "Analisando hardware e arquitetura da máquina..."
if [ -f "$DOTFILES_DIR/scripts/soberano-cpu-env.sh" ]; then
    # shellcheck disable=SC1091
    source "$DOTFILES_DIR/scripts/soberano-cpu-env.sh"
    soberano_detect_env
else
    HOST_ARCH="$(uname -m)"
    DISTRO_ID="arch"
    DISTRO_NAME="Arch Linux"
    RAW_CPU=$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs 2>/dev/null || echo "Processador Desconhecido")
    CPU_MODEL=$(echo "$RAW_CPU" | sed -E "s/ [0-9]+-Core Processor//; s/ Processor//; s/ CPU//; s/@.*//" | xargs)
    CPU_CORES=$(nproc --all 2>/dev/null || echo 4)
    SAFE_JOBS="$CPU_CORES"
    RAM_GB=$(grep MemTotal /proc/meminfo | awk '{printf "%.1f GB", $2/1024/1024}' 2>/dev/null || echo "4.0 GB")
    CPU_ARCH="native"
    CPU_SIMD="Padrão"
    OPTIMIZED_CFLAGS="-march=native -O3 -pipe -fno-plt"
    OPTIMIZED_CXXFLAGS="$OPTIMIZED_CFLAGS"
    OPTIMIZED_MAKEFLAGS="-j${CPU_CORES}"
    OPTIMIZED_RUSTFLAGS="-C target-cpu=native"
fi
INSTALL_OPTIMIZE=true

HAS_NVIDIA=false
HAS_AMD_GPU=false
HAS_INTEL_GPU=false
IS_LAPTOP=false
IS_VM=false

NVIDIA_NAME=""
AMD_NAME=""
INTEL_NAME=""
GPU_DESC=""

get_clean_gpu_name() {
    local raw="$1"
    local m
    m=$(echo "$raw" | grep -oP "\[\K[^\]]+(?=\])" 2>/dev/null | tail -1 | sed -E "s/ Lite Hash Rate//; s/ LHR//" | xargs)
    if [ -z "$m" ]; then
        m=$(echo "$raw" | sed -E "s/.*: //; s/ \(rev .*\)//" | xargs)
    fi
    echo "$m"
}

if command -v lspci >/dev/null 2>&1; then
    PCI_DISPLAYS=$(lspci 2>/dev/null | grep -iE "(vga|3d|display)" || true)
    if echo "$PCI_DISPLAYS" | grep -qi "\bnvidia\b"; then
        HAS_NVIDIA=true
        RAW_NV=$(echo "$PCI_DISPLAYS" | grep -i "\bnvidia\b" | head -1)
        NVIDIA_NAME="NVIDIA $(get_clean_gpu_name "$RAW_NV")"
        GPU_DESC+="$NVIDIA_NAME "
    fi
    if echo "$PCI_DISPLAYS" | grep -qiE "\b(amd|radeon|amdgpu)\b|advanced micro devices"; then
        HAS_AMD_GPU=true
        RAW_AMD=$(echo "$PCI_DISPLAYS" | grep -iE "\b(amd|radeon|amdgpu)\b|advanced micro devices" | head -1)
        AMD_NAME="AMD $(get_clean_gpu_name "$RAW_AMD")"
        [ "$HAS_NVIDIA" = true ] && AMD_NAME+=" (iGPU)"
        GPU_DESC+="$AMD_NAME "
    fi
    if echo "$PCI_DISPLAYS" | grep -qi "\bintel\b"; then
        HAS_INTEL_GPU=true
        RAW_INTEL=$(echo "$PCI_DISPLAYS" | grep -i "\bintel\b" | head -1)
        INTEL_NAME="Intel $(get_clean_gpu_name "$RAW_INTEL")"
        [ "$HAS_NVIDIA" = true ] && INTEL_NAME+=" (iGPU)"
        GPU_DESC+="$INTEL_NAME "
    fi
    if echo "$PCI_DISPLAYS" | grep -qiE "(vmware|virtualbox|qemu|virtio|bochs)"; then
        IS_VM=true
        GPU_DESC="Ambiente Virtualizado (VM) "
    fi
fi
[ -z "$GPU_DESC" ] && GPU_DESC="Vídeo Padrão Genérico"

if ls /sys/class/power_supply/BAT* >/dev/null 2>&1; then
    IS_LAPTOP=true
fi

# 2b. Existing Soberano / Hyprland / Desktop State Detection
INSTALL_STATE="clean"
INSTALL_STATE_LABEL="Instalação Limpa (Sistema novo)"
SOBERANO_INSTALLED=false
HAS_HYPRLAND_EXISTING=false
EXISTING_BACKUP_TARGETS=()
COMPETING_DESKTOP_COMPONENTS=()

SOBERANO_HYPR_SRC="$(readlink -f "${DOTFILES_DIR}/config/hypr" 2>/dev/null || echo "${DOTFILES_DIR}/config/hypr")"
CUR_HYPR_TARGET=""
if [ -L "${CONFIG_DIR}/hypr" ]; then
    CUR_HYPR_TARGET="$(readlink -f "${CONFIG_DIR}/hypr" 2>/dev/null || true)"
fi

if [ "$CUR_HYPR_TARGET" = "$SOBERANO_HYPR_SRC" ] || [ -f "${CONFIG_DIR}/soberano/system.conf" ] || [ -x "$HOME/.local/bin/soberano-update" ]; then
    SOBERANO_INSTALLED=true
fi

if command -v Hyprland >/dev/null 2>&1 || pacman -Qq hyprland >/dev/null 2>&1 || [ -e "${CONFIG_DIR}/hypr" ] || [ -L "${CONFIG_DIR}/hypr" ]; then
    HAS_HYPRLAND_EXISTING=true
fi

for _cfg_dir in hypr wayle matugen fuzzel kitty btop fastfetch fish swappy; do
    _cfg_target="${CONFIG_DIR}/${_cfg_dir}"
    _cfg_expected="$(readlink -f "${DOTFILES_DIR}/config/${_cfg_dir}" 2>/dev/null || echo "${DOTFILES_DIR}/config/${_cfg_dir}")"
    if [ -L "$_cfg_target" ]; then
        _cfg_cur="$(readlink -f "$_cfg_target" 2>/dev/null || true)"
        if [ "$_cfg_cur" != "$_cfg_expected" ]; then
            EXISTING_BACKUP_TARGETS+=("${_cfg_dir}")
        fi
    elif [ -e "$_cfg_target" ]; then
        EXISTING_BACKUP_TARGETS+=("${_cfg_dir}")
    fi
done

for _comp in waybar hyprpanel swaync dunst mako quickshell rofi wofi; do
    if command -v "$_comp" >/dev/null 2>&1 || pacman -Qq "$_comp" >/dev/null 2>&1; then
        COMPETING_DESKTOP_COMPONENTS+=("$_comp")
    fi
done

# Detect optional CachyOS GUI front-ends safe to remove (never touches keyring, mirrors, kernel or settings)
CACHYOS_GUI_APPS=()
if [ "$DISTRO_ID" = "cachyos" ]; then
    for _cachy_app in cachyos-hello cachyos-packageinstaller cachy-update octopi; do
        if pacman -Qq "$_cachy_app" >/dev/null 2>&1; then
            CACHYOS_GUI_APPS+=("$_cachy_app")
        fi
    done
fi

if [ "$SOBERANO_INSTALLED" = true ]; then
    INSTALL_STATE="soberano_installed"
    INSTALL_STATE_LABEL="Soberano já instalado (Reinstalação / Ajuste)"
elif [ "$HAS_HYPRLAND_EXISTING" = true ]; then
    INSTALL_STATE="existing_hyprland"
    INSTALL_STATE_LABEL="Hyprland pré-existente detectado (Backup automático)"
elif [ ${#EXISTING_BACKUP_TARGETS[@]} -gt 0 ] || [ ${#COMPETING_DESKTOP_COMPONENTS[@]} -gt 0 ]; then
    INSTALL_STATE="existing_desktop"
    INSTALL_STATE_LABEL="Configs prévias detectadas (Backup automático)"
fi

# Detect existing Display Manager (avoid overriding existing SDDM/GDM/LightDM/Ly/greetd setups)
EXISTING_DM=""
if systemctl is-enabled display-manager.service >/dev/null 2>&1; then
    EXISTING_DM="$(basename "$(systemctl show -p Id --value display-manager.service 2>/dev/null || echo display-manager)" .service)"
else
    for _dm in sddm gdm lightdm lxdm ly ly@tty1 greetd; do
        if systemctl is-enabled "${_dm}.service" >/dev/null 2>&1 || systemctl is-active "${_dm}.service" >/dev/null 2>&1; then
            EXISTING_DM="$_dm"
            break
        fi
    done
fi

# Defaults
CHOSEN_GPU="AUTO"
INSTALL_PROFILE="${CLI_PROFILE:-full}"
BUILD_MODE="${CLI_BUILD_MODE:-binary}"
INSTALL_GAMING=false
INSTALL_SOBERANO_STEAM=false
if command -v steam >/dev/null 2>&1 || [ -d "$HOME/.local/share/Steam" ]; then
    INSTALL_SOBERANO_STEAM=true
fi
# EAC Sandbox is ALWAYS opt-in (default disabled even in --full / --auto)
INSTALL_EAC_SANDBOX=false
INSTALL_SHADERS=true
INSTALL_OPTIMIZE=true
INSTALL_AUTOUPDATE=true
INSTALL_LIVEWALLPAPER=false
REMOVE_CACHYOS_APPS="$CLI_CLEAN_CACHYOS"
INSTALL_GREETD=false
# Enable greetd + tuigreet whenever no display manager is installed yet and this is not
# a reinstall over an existing Hyprland/Soberano setup (do not gate on INSTALL_STATE="clean"
# because CachyOS's default fish shell creates ~/.config/fish before the installer runs).
if [ -z "$EXISTING_DM" ] && [ "$SOBERANO_INSTALLED" = false ] && [ "$HAS_HYPRLAND_EXISTING" = false ]; then
    INSTALL_GREETD=true
fi
if [ "$INSTALL_PROFILE" = "minimal" ]; then
    INSTALL_LIVEWALLPAPER=false
    INSTALL_SHADERS=false
    INSTALL_SOBERANO_STEAM=false
fi
if [ "$CLI_LIVEWALLPAPER" = "off" ]; then
    INSTALL_LIVEWALLPAPER=false
elif [ "$CLI_LIVEWALLPAPER" = "on" ]; then
    INSTALL_LIVEWALLPAPER=true
fi
if [ "$CLI_SOBERANO_STEAM" = "off" ]; then
    INSTALL_SOBERANO_STEAM=false
elif [ "$CLI_SOBERANO_STEAM" = "on" ]; then
    INSTALL_SOBERANO_STEAM=true
fi
if [ "$CLI_EAC_SANDBOX" = "off" ]; then
    INSTALL_EAC_SANDBOX=false
elif [ "$CLI_EAC_SANDBOX" = "on" ]; then
    INSTALL_EAC_SANDBOX=true
fi
ENABLE_TOUCHPAD="$IS_LAPTOP"
CHOSEN_THEME="1"
if [ -f "${XDG_CACHE_HOME:-$HOME/.cache}/soberano_active_theme.txt" ]; then
    _cur_t=$(tr -d '[:space:]' < "${XDG_CACHE_HOME:-$HOME/.cache}/soberano_active_theme.txt" 2>/dev/null || true)
    [[ "$_cur_t" =~ ^[0-9]+$ ]] && [ "$_cur_t" -ge 1 ] && [ "$_cur_t" -le 23 ] && CHOSEN_THEME="$_cur_t"
fi

# Setup High-Contrast Dark Theme for Dialog (Eliminates low-contrast purple/lavender)
TMP_DIALOGRC=$(mktemp)
cat << 'EOF' > "$TMP_DIALOGRC"
use_shadow = OFF
use_colors = ON
screen_color = (WHITE,BLACK,OFF)
shadow_color = (BLACK,BLACK,OFF)
dialog_color = (WHITE,BLACK,OFF)
title_color = (YELLOW,BLACK,ON)
border_color = (WHITE,BLACK,ON)
button_active_color = (BLACK,GREEN,ON)
button_inactive_color = (WHITE,BLACK,OFF)
button_key_active_color = (BLACK,GREEN,ON)
button_key_inactive_color = (YELLOW,BLACK,OFF)
button_label_active_color = (BLACK,GREEN,ON)
button_label_inactive_color = (WHITE,BLACK,OFF)
inputbox_color = (WHITE,BLACK,OFF)
inputbox_border_color = (WHITE,BLACK,ON)
searchbox_color = (WHITE,BLACK,OFF)
searchbox_title_color = (YELLOW,BLACK,ON)
searchbox_border_color = (WHITE,BLACK,ON)
position_indicator_color = (YELLOW,BLACK,ON)
menubox_color = (WHITE,BLACK,OFF)
menubox_border_color = (WHITE,BLACK,ON)
item_color = (WHITE,BLACK,OFF)
item_selected_color = (BLACK,GREEN,ON)
tag_color = (YELLOW,BLACK,ON)
tag_selected_color = (BLACK,GREEN,ON)
tag_key_color = (YELLOW,BLACK,OFF)
tag_key_selected_color = (BLACK,GREEN,ON)
check_color = (WHITE,BLACK,OFF)
check_selected_color = (BLACK,GREEN,ON)
uarrow_color = (GREEN,BLACK,ON)
darrow_color = (GREEN,BLACK,ON)
itemhelp_color = (WHITE,BLACK,OFF)
form_active_text_color = (BLACK,GREEN,ON)
form_text_color = (WHITE,BLACK,OFF)
form_item_readonly_color = (WHITE,BLACK,OFF)
gauge_color = (WHITE,BLACK,ON)
border2_color = (WHITE,BLACK,ON)
searchbox_border2_color = (WHITE,BLACK,ON)
menubox_border2_color = (WHITE,BLACK,ON)
EOF
export DIALOGRC="$TMP_DIALOGRC"
trap 'rm -f "$TMP_DIALOGRC"; [ -n "${SUDO_KEEPALIVE_PID:-}" ] && kill "$SUDO_KEEPALIVE_PID" 2>/dev/null || true' EXIT

# 3. Interactive Dialog Interface (Gentoo-Style)
if [ "$INTERACTIVE" = true ] && command -v dialog >/dev/null 2>&1; then
    # Screen 1: Welcome & Hardware Diagnosis
    DIAG_MSG="\Zb\Z2Diagnóstico da máquina concluído com sucesso!\ZB\Zn\n\n"
    DIAG_MSG+=" • \Zb\Z7Sistema Base:\Zn       $DISTRO_NAME ($HOST_ARCH)\n"
    DIAG_MSG+=" • \Zb\Z7Processador:\Zn        $CPU_MODEL (${CPU_CORES}t)\n"
    DIAG_MSG+=" • \Zb\Z7Memória RAM:\Zn        $RAM_GB (Jobs anti-OOM: -j${SAFE_JOBS})\n"
    DIAG_MSG+=" • \Zb\Z7Microarquitetura:\Zn   $CPU_ARCH (SIMD: $CPU_SIMD)\n"
    DIAG_MSG+=" • \Zb\Z7Flags de Build:\Zn     CFLAGS=\"$OPTIMIZED_CFLAGS\"\n"
    DIAG_MSG+=" • \Zb\Z7Rust Native:\Zn        RUSTFLAGS=\"$OPTIMIZED_RUSTFLAGS\"\n"
    if [ -n "$NVIDIA_NAME" ]; then
        DIAG_MSG+=" • \Zb\Z7GPU Dedicada:\Zn      $NVIDIA_NAME\n"
    fi
    if [ -n "$AMD_NAME" ]; then
        DIAG_MSG+=" • \Zb\Z7GPU Integrada:\Zn     $AMD_NAME\n"
    fi
    if [ -n "$INTEL_NAME" ]; then
        DIAG_MSG+=" • \Zb\Z7GPU Integrada:\Zn     $INTEL_NAME\n"
    fi
    if [ "$IS_VM" = true ]; then
        DIAG_MSG+=" • \Zb\Z7Aceleração:\Zn        Ambiente Virtual (VM)\n"
    fi
    DIAG_MSG+=" • \Zb\Z7Tipo de Máquina:\Zn    $([ "$IS_LAPTOP" = true ] && echo "Notebook (Touchpad)" || echo "Desktop")\n"
    DIAG_MSG+=" • \Zb\Z7Virtualização:\Zn      $([ "$IS_VM" = true ] && echo "Sim (VM)" || echo "Não (Físico)")\n"
    DIAG_MSG+=" • \Zb\Z7Ambiente Detectado:\Zn $INSTALL_STATE_LABEL\n"
    if [ ${#EXISTING_BACKUP_TARGETS[@]} -gt 0 ]; then
        DIAG_MSG+=" • \Zb\Z3Backups (.bak):\Zn     ${EXISTING_BACKUP_TARGETS[*]}\n"
    fi
    if [ ${#COMPETING_DESKTOP_COMPONENTS[@]} -gt 0 ]; then
        DIAG_MSG+=" • \Zb\Z3Componentes prev.:\Zn ${COMPETING_DESKTOP_COMPONENTS[*]}\n"
    fi
    if [ "$SOBERANO_INSTALLED" = true ]; then
        DIAG_MSG+="\n \Zb\Z6Dica:\Zn Para updates do dia a dia use \Zbsoberano-sysup\ZB ou \Zbsoberano-update\ZB.\n"
    else
        DIAG_MSG+="\n"
    fi
    DIAG_MSG+="$(center_dialog_line 'Pressione \Zb\Z2<OK>\ZB\Zn para avançar para o instalador.' 72)"

    dialog --colors --cr-wrap \
        --backtitle "$BACKTITLE" \
        --title "\Zb\Z3 Diagnóstico de Hardware & Compilação \ZB\Zn" \
        --msgbox "$(printf "%b" "$DIAG_MSG")" \
        22 76

    # Screen 2: GPU Drivers Selection
    GPU_RADIO=(
        "NVIDIA_HYBRID" "Híbrido NVIDIA + AMD/Intel (iGPU + dGPU)" "$([ "$HAS_NVIDIA" = true ] && [ "$HAS_AMD_GPU" = true -o "$HAS_INTEL_GPU" = true ] && echo "on" || echo "off")"
        "NVIDIA_ONLY"   "Apenas NVIDIA proprietário (nvidia-utils + dkms)" "$([ "$HAS_NVIDIA" = true ] && [ "$HAS_AMD_GPU" = false -a "$HAS_INTEL_GPU" = false ] && echo "on" || echo "off")"
        "AMD_ONLY"      "Apenas AMD (Mesa + Vulkan-Radeon + VA-API)" "$([ "$HAS_NVIDIA" = false ] && [ "$HAS_AMD_GPU" = true ] && echo "on" || echo "off")"
        "INTEL_ONLY"    "Apenas Intel (Mesa + Vulkan-Intel + Media Driver)" "$([ "$HAS_NVIDIA" = false ] && [ "$HAS_INTEL_GPU" = true ] && echo "on" || echo "off")"
        "VM"            "Ambiente Virtualizado (VMware / QEMU / VirGL)" "$([ "$IS_VM" = true ] && echo "on" || echo "off")"
        "GENERIC"       "Drivers Genéricos Mesa / Compatibilidade" "off"
    )

    CHOSEN_GPU=$(dialog --colors \
        --backtitle "$BACKTITLE" \
        --title "\Zb\Z3 Seleção de Drivers de Vídeo \ZB\Zn" \
        --radiolist \
"Selecione o perfil de aceleração gráfica para sua placa de vídeo:\n(Pré-selecionado de acordo com seu hardware)" \
        16 74 6 \
        "${GPU_RADIO[@]}" \
        3>&1 1>&2 2>&3) || CHOSEN_GPU="AUTO"

    # Screen 2b: Profile & Native Compilation Mode
    if [ -z "$CLI_PROFILE" ] || [ -z "$CLI_BUILD_MODE" ]; then
        SYS_MODE=$(dialog --colors \
            --backtitle "$BACKTITLE" \
            --title "\Zb\Z3 Perfil do Sistema & Estratégia de Compilação \ZB\Zn" \
            --radiolist \
"Escolha o perfil e como instalar/atualizar a suíte Rust para $CPU_ARCH (-j$SAFE_JOBS):\n(Define o padrão das futuras atualizações — alterável depois em Super + Alt + U)" \
            18 82 5 \
            "FULL_BIN"     "Completo + Pré-compilado  (Rápido • repo/AUR + suíte Rust portátil)" "$([ "$INSTALL_PROFILE" = "full" ] && [ "$BUILD_MODE" = "binary" ] && echo "on" || echo "off")" \
            "FULL_PARTIAL" "Completo + Híbrido Rust   (Repo rápido + compila suíte Rust na CPU)" "$([ "$INSTALL_PROFILE" = "full" ] && [ "$BUILD_MODE" = "partial" ] && echo "on" || echo "off")" \
            "FULL_SRC"     "Completo + Compilação Máx (Compila núcleo Arch/AUR + suíte Rust na CPU)" "$([ "$INSTALL_PROFILE" = "full" ] && [ "$BUILD_MODE" = "source" ] && echo "on" || echo "off")" \
            "MINIMAL_BIN"  "Minimal + Pré-compilado   (~500MB menor • Hyprland + Bar + suíte Rust)" "$([ "$INSTALL_PROFILE" = "minimal" ] && [ "$BUILD_MODE" = "binary" ] && echo "on" || echo "off")" \
            "MINIMAL_SRC"  "Minimal + Compilado       (Enxuto ao extremo e compilado nativamente)" "$([ "$INSTALL_PROFILE" = "minimal" ] && [ "$BUILD_MODE" = "source" ] && echo "on" || echo "off")" \
            3>&1 1>&2 2>&3) || SYS_MODE="FULL_BIN"

        case "$SYS_MODE" in
            FULL_PARTIAL) INSTALL_PROFILE="full";    BUILD_MODE="partial" ;;
            FULL_SRC)     INSTALL_PROFILE="full";    BUILD_MODE="source" ;;
            MINIMAL_BIN)  INSTALL_PROFILE="minimal"; BUILD_MODE="binary"; INSTALL_LIVEWALLPAPER=false; INSTALL_SHADERS=false ;;
            MINIMAL_SRC)  INSTALL_PROFILE="minimal"; BUILD_MODE="source"; INSTALL_LIVEWALLPAPER=false; INSTALL_SHADERS=false ;;
            *)            INSTALL_PROFILE="full";    BUILD_MODE="binary" ;;
        esac
    fi

    # Screen 3: Optional Components Checklist
    CHECKLIST_ITEMS=(
        "CORE"          "Hyprland Lua + Wayle Shell + Matugen + Polkit 1,09 MB (Rust)" "on"
        "AUDIO"         "PipeWire + WirePlumber + Soberano Audio (Rust 2,6 MB PSS)" "on"
        "FONTS"         "Nerd Fonts (JetBrainsMono, Meslo) + Emojis" "on"
        "TOOLS"         "Suíte Nativa: Launcher 13 layouts, Shot, Session/S4, Overview, Doctor" "on"
        "OPTIMIZE"      "Otimizar Makepkg com CFLAGS nativos (-march=native -j$SAFE_JOBS)" "on"
        "AUTOUPDATE"    "Atualização Contínua Git + Central SysUp (Modo Autônomo opt-in)" "on"
        "LIVEWALLPAPER" "Wallpaper Engine Steam (Opcional • requer app Steam; compila do GitHub)" "$([ "$INSTALL_LIVEWALLPAPER" = true ] && echo "on" || echo "off")"
        "SHADERS"       "Shaders GLSL para Hyprland (Super + Alt + S)" "$([ "$INSTALL_SHADERS" = true ] && echo "on" || echo "off")"
        "GAMING"        "Stack Gamer (Steam, Gamemode, MangoHud, Wine)" "$([ "$INSTALL_GAMING" = true ] && echo "on" || echo "off")"
        "SOBERANO_STEAM" "Soberano Steam Nativo (Opcional • Cliente Rust 0% CEF + Loja + 8 temas)" "$([ "$INSTALL_SOBERANO_STEAM" = true ] && echo "on" || echo "off")"
        "EAC_SANDBOX"   "Soberano EAC Sandbox (Opcional • Epic Games AppImage + EAC Linux v2 isolado)" "$([ "$INSTALL_EAC_SANDBOX" = true ] && echo "on" || echo "off")"
    )
    if [ -z "$EXISTING_DM" ]; then
        CHECKLIST_ITEMS+=("LOGIN_MGR" "Login gráfico 60 FPS (Soberano Greeter WGSL + fallback tuigreet)" "$([ "$INSTALL_GREETD" = true ] && echo "on" || echo "off")")
    else
        CHECKLIST_ITEMS+=("LOGIN_MGR" "Substituir ${EXISTING_DM} pelo Soberano Greeter (60 FPS WGSL + fallback tuigreet)" "off")
    fi
    if [ "$DISTRO_ID" = "cachyos" ] && [ ${#CACHYOS_GUI_APPS[@]} -gt 0 ]; then
        CHECKLIST_ITEMS+=("CLEAN_CACHYOS" "Remover apps GUI CachyOS (${CACHYOS_GUI_APPS[*]}) • mantém base/kernel" "$([ "$REMOVE_CACHYOS_APPS" = true ] && echo "on" || echo "off")")
    fi
    CHECKLIST_ROWS=$(( ${#CHECKLIST_ITEMS[@]} / 3 ))

    COMPONENTS=$(dialog --colors \
        --backtitle "$BACKTITLE" \
        --title "\Zb\Z3 Componentes e Módulos do Sistema \ZB\Zn" \
        --checklist \
"Escolha os pacotes e recursos que deseja instalar no seu sistema:\nUse [Espaço] para marcar/desmarcar e [Enter] para confirmar." \
        21 78 "$CHECKLIST_ROWS" \
        "${CHECKLIST_ITEMS[@]}" \
        3>&1 1>&2 2>&3) || true

    if echo "$COMPONENTS" | grep -qw "GAMING"; then INSTALL_GAMING=true; fi
    if echo "$COMPONENTS" | grep -qw "SOBERANO_STEAM"; then INSTALL_SOBERANO_STEAM=true; else INSTALL_SOBERANO_STEAM=false; fi
    if echo "$COMPONENTS" | grep -qw "EAC_SANDBOX"; then INSTALL_EAC_SANDBOX=true; else INSTALL_EAC_SANDBOX=false; fi
    if echo "$COMPONENTS" | grep -qw "LIVEWALLPAPER"; then INSTALL_LIVEWALLPAPER=true; else INSTALL_LIVEWALLPAPER=false; fi
    if echo "$COMPONENTS" | grep -qw "SHADERS"; then INSTALL_SHADERS=true; else INSTALL_SHADERS=false; fi
    if echo "$COMPONENTS" | grep -qw "OPTIMIZE"; then INSTALL_OPTIMIZE=true; else INSTALL_OPTIMIZE=false; fi
    if echo "$COMPONENTS" | grep -qw "AUTOUPDATE"; then INSTALL_AUTOUPDATE=true; else INSTALL_AUTOUPDATE=false; fi
    if echo "$COMPONENTS" | grep -qw "CLEAN_CACHYOS"; then REMOVE_CACHYOS_APPS=true; else REMOVE_CACHYOS_APPS=false; fi
    if echo "$COMPONENTS" | grep -qw "LOGIN_MGR"; then INSTALL_GREETD=true; else INSTALL_GREETD=false; fi

    # Screen 4: Initial Soberano Unified Theme Bundle Selection
    THEME_CHOICES=(
        "1"  "Nordic Slate        (Chips Sobrio • Neutral • Fast-Snappy)" "$([ "$CHOSEN_THEME" = "1" ] && echo "on" || echo "off")"
        "2"  "Cyberpunk Glow      (Cyber-Deck + HUD • Vibrant • Cyberpunk)" "$([ "$CHOSEN_THEME" = "2" ] && echo "on" || echo "off")"
        "3"  "Catppuccin Velvet   (Pílula Aveludada • Tonal-Spot • Soft-Bloom)" "$([ "$CHOSEN_THEME" = "3" ] && echo "on" || echo "off")"
        "4"  "Japanese Minimalist (Shoji + Hanko HUD • Fidelity • Washi-Zen)" "$([ "$CHOSEN_THEME" = "4" ] && echo "on" || echo "off")"
        "5"  "Everforest Mist     (Ilhas Orgânicas • Content • Cozy-Cinematic)" "$([ "$CHOSEN_THEME" = "5" ] && echo "on" || echo "off")"
        "6"  "Crimson Eclipse     (Corona HUD 0px • Expressive • Eclipse-Corona)" "$([ "$CHOSEN_THEME" = "6" ] && echo "on" || echo "off")"
        "7"  "Aurora Soundstage   (CAVA + Spectrum • Rainbow • Vibrance)" "$([ "$CHOSEN_THEME" = "7" ] && echo "on" || echo "off")"
        "8"  "Tokyo Sakura        (Top-Notch Flush • Expressive • Bouncy-Spring)" "$([ "$CHOSEN_THEME" = "8" ] && echo "on" || echo "off")"
        "9"  "Glassmorphism Frost (Cristal Glacial • Vibrant • Frost-Lens)" "$([ "$CHOSEN_THEME" = "9" ] && echo "on" || echo "off")"
        "10" "ROG Cyber-HUD       (Cockpit ROG Wing • Expressive • Fast-Snappy)" "$([ "$CHOSEN_THEME" = "10" ] && echo "on" || echo "off")"
        "11" "Swiss Editorial     (Editorial + Grid • Fidelity • Swiss-Grid)" "$([ "$CHOSEN_THEME" = "11" ] && echo "on" || echo "off")"
        "12" "Retro Terminal      (TTY + Scanlines • Neutral • CRT-Retro)" "$([ "$CHOSEN_THEME" = "12" ] && echo "on" || echo "off")"
        "13" "Archipelago Float   (Trio de Ilhas • Tonal-Spot • Cozy-Cinematic)" "$([ "$CHOSEN_THEME" = "13" ] && echo "on" || echo "off")"
        "14" "macOS Dock          (Dock Cápsula Base • Vibrant • Bouncy-Spring)" "$([ "$CHOSEN_THEME" = "14" ] && echo "on" || echo "off")"
        "15" "Stealth Dark        (Wings P&B + HUD • Neutral • Stealth-Noir)" "$([ "$CHOSEN_THEME" = "15" ] && echo "on" || echo "off")"
        "16" "Blueprint Cyanotype (Carimbo Prancha • Vibrant • Plotter-Draft)" "$([ "$CHOSEN_THEME" = "16" ] && echo "on" || echo "off")"
        "17" "Portal C-137        (Cápsulas Lab C137 • Vibrant • Portal-Warp)" "$([ "$CHOSEN_THEME" = "17" ] && echo "on" || echo "off")"
        "18" "Baphomet Sigil      (Altar Hermético • Fidelity • Ritual-Flame)" "$([ "$CHOSEN_THEME" = "18" ] && echo "on" || echo "off")"
        "19" "Chronos Astrolabe   (Observatório Base • Fidelity • Horology-Tick)" "$([ "$CHOSEN_THEME" = "19" ] && echo "on" || echo "off")"
        "20" "Radar Sonar         (Escopo Abissal • Vibrant • Sonar-Sweep)" "$([ "$CHOSEN_THEME" = "20" ] && echo "on" || echo "off")"
        "21" "Origami Paper       (Trilho Dobrado • Fidelity • Origami-Fold)" "$([ "$CHOSEN_THEME" = "21" ] && echo "on" || echo "off")"
        "22" "Synthwave Tape      (Deck Hi-Fi VU • Expressive • Analog-Glide)" "$([ "$CHOSEN_THEME" = "22" ] && echo "on" || echo "off")"
        "23" "Biolum Reef         (Santuário Abissal • Rainbow • Bio-Drift)" "$([ "$CHOSEN_THEME" = "23" ] && echo "on" || echo "off")"
    )

    CHOSEN_THEME=$(dialog --colors \
        --backtitle "$BACKTITLE" \
        --title "\Zb\Z3 Tema Inicial Soberano (23 Nativos + 25 Loja GitHub) \ZB\Zn" \
        --radiolist \
"Escolha o tema inicial (Barra Wayle + HUD + Bloqueio 60 FPS + Cursor + Som + Shader):\n(No Studio Super + Ctrl + B há +25 temas na Loja, 26 barras e Menu em 13 layouts)" \
        22 80 15 \
        "${THEME_CHOICES[@]}" \
        3>&1 1>&2 2>&3) || CHOSEN_THEME="${CHOSEN_THEME:-1}"

    # Screen 5: Final Confirmation
    CONFIRM_MSG="Deseja iniciar a instalação com as seguintes opções?\n\n"
    CONFIRM_MSG+=" • \Zb\Z7Ambiente Atual:\Zn    $INSTALL_STATE_LABEL\n"
    CONFIRM_MSG+=" • \Zb\Z7Distro / Arch:\Zn     $DISTRO_NAME ($HOST_ARCH)\n"
    CONFIRM_MSG+=" • \Zb\Z7Perfil / Build:\Zn    ${INSTALL_PROFILE^^} • $(build_mode_label "$BUILD_MODE")\n"
    CONFIRM_MSG+=" • \Zb\Z7Perfil GPU:\Zn        $CHOSEN_GPU\n"
    CONFIRM_MSG+=" • \Zb\Z7Tema Inicial:\Zn      Tema Soberano #$CHOSEN_THEME\n"
    CONFIRM_MSG+=" • \Zb\Z7Otimização Makepkg:\Zn $([ "$INSTALL_OPTIMIZE" = true ] && echo "CFLAGS/MAKEFLAGS ($CPU_ARCH • -j$SAFE_JOBS)" || echo "Padrão Arch Linux")\n"
    CONFIRM_MSG+=" • \Zb\Z7Auto-Atualização:\Zn  $([ "$INSTALL_AUTOUPDATE" = true ] && echo "Ativo (Sincronização contínua via Git)" || echo "Manual")\n"
    CONFIRM_MSG+=" • \Zb\Z7Wallpaper Engine:\Zn  $([ "$INSTALL_LIVEWALLPAPER" = true ] && echo "Sim (Vídeos e cenas animadas)" || echo "Não (Apenas estáticos awww)")\n"
    CONFIRM_MSG+=" • \Zb\Z7Stack Gamer:\Zn       $([ "$INSTALL_GAMING" = true ] && echo "Sim" || echo "Não")\n"
    CONFIRM_MSG+=" • \Zb\Z7Shaders GLSL:\Zn      $([ "$INSTALL_SHADERS" = true ] && echo "Sim" || echo "Não")\n"
    CONFIRM_MSG+=" • \Zb\Z7Menu de Login:\Zn     $([ "$INSTALL_GREETD" = true ] && echo "Soberano Greeter (WGSL 60 FPS + fallback tuigreet)" || echo "${EXISTING_DM:-Manual via TTY}")\n"
    CONFIRM_MSG+=" • \Zb\Z7Gestos Touchpad:\Zn   $([ "$ENABLE_TOUCHPAD" = true ] && echo "Ativo" || echo "Desativado")\n\n"

    if [ "$DRY_RUN" = true ]; then
        CONFIRM_MSG+="\Zb\Z3[MODO DE TESTE / DRY-RUN ATIVO]\ZB\Zn\nNenhum pacote será instalado e nenhuma alteração será feita."
    elif [ ${#EXISTING_BACKUP_TARGETS[@]} -gt 0 ]; then
        CONFIRM_MSG+="Backup automático para *.bak.<ts> em: ${EXISTING_BACKUP_TARGETS[*]}"
    else
        CONFIRM_MSG+="Seus arquivos antigos terão backup automático antes da substituição."
    fi

    dialog --colors --cr-wrap \
        --backtitle "$BACKTITLE" \
        --title "\Zb\Z2 Confirmar Instalação \ZB\Zn" \
        --yesno "$(printf "%b" "$CONFIRM_MSG")" \
        20 76 || {
            dialog --clear; clear; echo "Instalação cancelada pelo usuário."; exit 0;
        }
    dialog --clear
fi

# Dry-run early exit (Safety lock: never modifies anything)
if [ "$DRY_RUN" = true ]; then
    if [ "$INTERACTIVE" = true ] && command -v dialog >/dev/null 2>&1; then
        REPORT_MSG="\Zb\Z2Simulação concluída com sucesso!\ZB\Zn\n\n"
        REPORT_MSG+="Aqui está o que o instalador realizaria na máquina real:\n\n"
        REPORT_MSG+=" • \Zb\Z7Ambiente Atual:\Zn     $INSTALL_STATE_LABEL\n"
        REPORT_MSG+=" • \Zb\Z7Sistema / Arch:\Zn     $DISTRO_NAME ($HOST_ARCH)\n"
        REPORT_MSG+=" • \Zb\Z7Perfil / Build:\Zn    ${INSTALL_PROFILE^^} • $(build_mode_label "$BUILD_MODE")\n"
        REPORT_MSG+=" • \Zb\Z7Perfil de GPU:\Zn       $CHOSEN_GPU\n"
        REPORT_MSG+=" • \Zb\Z7Stack de Drivers:\Zn    $([ "$CHOSEN_GPU" = "NVIDIA_HYBRID" -o "$CHOSEN_GPU" = "NVIDIA_ONLY" ] && echo "nvidia-utils, egl-wayland" || echo "mesa, vulkan")\n"
        REPORT_MSG+=" • \Zb\Z7Otimização Makepkg:\Zn $([ "$INSTALL_OPTIMIZE" = true ] && echo "makepkg.conf calibrado para $CPU_ARCH ($CPU_SIMD) com -j$SAFE_JOBS" || echo "Ignorado")\n"
        REPORT_MSG+=" • \Zb\Z7Auto-Atualização:\Zn  $([ "$INSTALL_AUTOUPDATE" = true ] && echo "systemd timer ativado (soberano-autoupdate.timer)" || echo "Manual")\n"
        REPORT_MSG+=" • \Zb\Z7Stack Gráfica:\Zn       $([ "$INSTALL_PROFILE" = "minimal" ] && echo "Núcleo Minimal (Hyprland + Wayle + Matugen + Kitty + 24 tools Rust)" || echo "Completa (Hyprland + Wayle + Matugen + PipeWire + Fontes + 24 tools Rust)")\n"
        REPORT_MSG+=" • \Zb\Z7Tema Inicial:\Zn      Tema Soberano #$CHOSEN_THEME\n"
        REPORT_MSG+=" • \Zb\Z7Wallpaper Engine:\Zn    $([ "$INSTALL_LIVEWALLPAPER" = true ] && echo "linux-wallpaperengine (Vídeos Steam)" || echo "Ignorado (Apenas estáticos awww)")\n"
        REPORT_MSG+=" • \Zb\Z7Stack Gamer:\Zn         $([ "$INSTALL_GAMING" = true ] && echo "Steam, Gamemode, Mangohud, Wine" || echo "Ignorado")\n"
        REPORT_MSG+=" • \Zb\Z7Shaders Hyprland:\Zn    $([ "$INSTALL_SHADERS" = true ] && echo "Ativados (Super + Alt + S)" || echo "Ignorado")\n"
        REPORT_MSG+=" • \Zb\Z7Menu de Login:\Zn       $([ "$INSTALL_GREETD" = true ] && echo "Soberano Greeter (WGSL 60 FPS + fallback tuigreet)" || echo "${EXISTING_DM:-Manual via TTY}")\n"
        REPORT_MSG+=" • \Zb\Z7Backups (.bak):\Zn       $([ ${#EXISTING_BACKUP_TARGETS[@]} -gt 0 ] && echo "${EXISTING_BACKUP_TARGETS[*]}" || echo "nenhum (links já alinhados ou ausentes)")\n\n"
        REPORT_MSG+="\Zb\Z2Status do Sistema:\ZB\Zn 100% Intacto (Zero alterações realizadas).\n\n"
        REPORT_MSG+="Para aplicar a instalação real quando desejar, basta rodar:\n"
        REPORT_MSG+="   \Zb./install.sh\ZB"

        dialog --colors --cr-wrap \
            --backtitle "$BACKTITLE" \
            --title "\Zb\Z2 Relatório de Simulação (Dry-Run Concluído) \ZB\Zn" \
            --msgbox "$(printf "%b" "$REPORT_MSG")" \
            23 76
        dialog --clear
        clear
    else
        printf "\n"
        success "================================================================"
        success "   RELATÓRIO DE SIMULAÇÃO (DRY-RUN CONCLUÍDO)"
        success "================================================================"
        printf " • Ambiente Atual:    %s\n" "$INSTALL_STATE_LABEL"
        printf " • Backups (.bak):    %s\n" "${EXISTING_BACKUP_TARGETS[*]:-nenhum}"
        if [ ${#COMPETING_DESKTOP_COMPONENTS[@]} -gt 0 ]; then
            printf " • Outros módulos:    %s\n" "${COMPETING_DESKTOP_COMPONENTS[*]}"
        fi
        printf " • Sistema / Arch:    %s (%s)\n" "$DISTRO_NAME" "$HOST_ARCH"
        printf " • Perfil / Build:    %s (%s)\n" "${INSTALL_PROFILE^^}" "$BUILD_MODE"
        printf " • Perfil de GPU:     %s\n" "$CHOSEN_GPU"
        printf " • Flags Makepkg:     %s\n" "$([ "$INSTALL_OPTIMIZE" = true ] && echo "$OPTIMIZED_CFLAGS ($CPU_ARCH) -j$SAFE_JOBS" || echo "Padrão")"
        printf " • Auto-Atualização:  %s\n" "$([ "$INSTALL_AUTOUPDATE" = true ] && echo "Ativo (Timer Git)" || echo "Manual")"
        printf " • Wallpaper Engine:  %s\n" "$([ "$INSTALL_LIVEWALLPAPER" = true ] && echo "Sim (linux-wallpaperengine)" || echo "Não (Apenas estáticos)")"
        printf " • Tema Soberano:     Tema #%s\n" "$CHOSEN_THEME"
        printf " • Stack Gamer:       %s\n" "$([ "$INSTALL_GAMING" = true ] && echo "Sim" || echo "Não")"
        printf " • Shaders GLSL:      %s\n" "$([ "$INSTALL_SHADERS" = true ] && echo "Sim" || echo "Não")"
        printf " • Menu de Login:     %s\n" "$([ "$INSTALL_GREETD" = true ] && echo "Soberano Greeter (WGSL 60 FPS + fallback tuigreet)" || echo "${EXISTING_DM:-Manual via TTY}")"
        if [ "$DISTRO_ID" = "cachyos" ] && [ ${#CACHYOS_GUI_APPS[@]} -gt 0 ]; then
            printf " • Limpar CachyOS:    %s\n" "$([ "$REMOVE_CACHYOS_APPS" = true ] && echo "Sim (${CACHYOS_GUI_APPS[*]})" || echo "Não (mantém: ${CACHYOS_GUI_APPS[*]})")"
        fi
        printf " • Status:            100%% Intacto (Modo de teste)\n\n"
    fi
    exit 0
fi

clear 2>/dev/null || true
info "Iniciando processo de instalação do Soberano (Desktop Wayland em Rust)..."

if [ "$REMOVE_CACHYOS_APPS" = true ] && [ ${#CACHYOS_GUI_APPS[@]} -gt 0 ]; then
    info "Removendo apps GUI redundantes do CachyOS (${CACHYOS_GUI_APPS[*]}) — mantendo base, keyring e kernel..."
    sudo pacman -Rns --noconfirm "${CACHYOS_GUI_APPS[@]}" || sudo pacman -R --noconfirm "${CACHYOS_GUI_APPS[@]}" || true
fi

# 4. Base Packages & Full Pacman Sync (avoids 404 mirror skew & partial-upgrade ABI breaks on clean Arch installs)
pacman_install() {
    local err_log
    err_log=$(mktemp)
    if sudo pacman -S --needed --noconfirm "$@" 2> >(tee "$err_log" >&2); then
        rm -f "$err_log"
        return 0
    fi
    if grep -qiE 'are in conflict|conflicting dependencies|em conflito|dependências conflitantes' "$err_log" 2>/dev/null; then
        rm -f "$err_log"
        error "Conflito de pacotes detectado no pacman (verifique a saída acima). Nenhum pacote foi removido automaticamente."
    fi
    rm -f "$err_log"
    warn "Pacman retornou erro (possível mirror 404/dessincronizado) — forçando sincronização completa (-Syyu) e tentando novamente..."
    sudo pacman -Syyu --noconfirm
    sudo pacman -S --needed --noconfirm "$@"
}

info "[1/6] Atualizando base de pacotes e sincronizando ferramentas essenciais..."
sudo pacman -Syu --noconfirm || {
    warn "Sincronização inicial falhou — forçando refresh completo dos repositórios (-Syyu)..."
    sudo pacman -Syyu --noconfirm
}
BASE_PKGS=(
    base-devel
    git
    curl
    wget
    jq
    expac
    pciutils
    pacman-contrib
)
if [ "$BUILD_MODE" = "source" ]; then
    BASE_PKGS+=(devtools)
fi
if [ "$BUILD_MODE" = "source" ] || [ "$BUILD_MODE" = "partial" ]; then
    # Respect rustup if already installed (rust and rustup conflict without Replaces)
    if ! pacman -T rust >/dev/null 2>&1; then
        BASE_PKGS+=(rust)
    fi
fi
pacman_install "${BASE_PKGS[@]}"

# 4.1 Native Compilation Optimization (makepkg Multi-CPU & Anti-OOM)
if [ "$INSTALL_OPTIMIZE" = true ]; then
    info "Configurando flags nativas de compilação em /etc/makepkg.conf.d..."
    if declare -F soberano_write_makepkg_native >/dev/null 2>&1; then
        soberano_write_makepkg_native
    else
        sudo mkdir -p /etc/makepkg.conf.d 2>/dev/null || true
        cat << EOF | sudo tee /etc/makepkg.conf.d/10-soberano-native.conf >/dev/null
# ==============================================================================
# Soberano Edition — Otimização Nativa Multi-CPU
# Microarquitetura Detectada: $CPU_ARCH ($CPU_SIMD)
# ==============================================================================
CFLAGS="$OPTIMIZED_CFLAGS"
CXXFLAGS="$OPTIMIZED_CXXFLAGS"
MAKEFLAGS="$OPTIMIZED_MAKEFLAGS"
RUSTFLAGS="$OPTIMIZED_RUSTFLAGS"
EOF
        mkdir -p "$HOME/.config/pacman" 2>/dev/null || true
        cp -f /etc/makepkg.conf.d/10-soberano-native.conf "$HOME/.config/pacman/makepkg.conf" 2>/dev/null || true
    fi
    success "Flags nativas ativadas: CFLAGS='$OPTIMIZED_CFLAGS' MAKEFLAGS='$OPTIMIZED_MAKEFLAGS'"
fi

# 5. AUR Helper Bootstrap (yay - compiled from source when BUILD_MODE=source or non-x86_64)
info "[2/6] Verificando AUR Helper (yay/paru)..."
AUR_CMD=""
if command -v yay >/dev/null 2>&1; then
    AUR_CMD="yay"
elif command -v paru >/dev/null 2>&1; then
    AUR_CMD="paru"
else
    YAY_PKG="yay-bin"
    if [ "$BUILD_MODE" = "source" ] || [ "$HOST_ARCH" != "x86_64" ]; then
        YAY_PKG="yay"
    fi
    info "Nenhum AUR helper encontrado. Instalando '$YAY_PKG' automaticamente..."
    TMP_YAY=$(mktemp -d)
    git -c credential.helper= -c terminal.prompt=false clone --depth 1 "https://aur.archlinux.org/${YAY_PKG}.git" "$TMP_YAY" </dev/null
    (cd "$TMP_YAY" && makepkg -si --noconfirm)
    rm -rf "$TMP_YAY"
    AUR_CMD="yay"
    success "'$YAY_PKG' instalado com sucesso!"
fi

# 6. GPU Packages based on selection or auto-probe
info "[3/6] Instalando drivers de vídeo e aceleração ($CHOSEN_GPU)..."
HAS_MULTILIB=false
if pacman -Sl multilib >/dev/null 2>&1; then
    HAS_MULTILIB=true
fi

has_nvidia_kernel_driver() {
    # Matches all Arch & CachyOS variants (linux-cachyos-*-nvidia*, nvidia-open-dkms, 580xx, etc.)
    pacman -T NVIDIA-MODULE >/dev/null 2>&1 && return 0
    local pkg
    for pkg in nvidia nvidia-dkms nvidia-open nvidia-open-dkms linux-cachyos-nvidia-open linux-cachyos-nvidia nvidia-580xx-dkms nvidia-580xx-open-dkms; do
        pacman -Q "$pkg" >/dev/null 2>&1 && return 0
    done
    return 1
}

pick_nvidia_driver_pkg() {
    local pkg
    for pkg in nvidia-open-dkms nvidia-open nvidia-dkms; do
        if pacman -Si "$pkg" >/dev/null 2>&1; then
            echo "$pkg"
            return 0
        fi
    done
    return 1
}

GPU_PKGS=()

case "$CHOSEN_GPU" in
    NVIDIA_HYBRID|NVIDIA_ONLY)
        GPU_PKGS+=(nvidia-utils egl-wayland)
        [ "$HAS_MULTILIB" = true ] && GPU_PKGS+=(lib32-nvidia-utils)
        if ! has_nvidia_kernel_driver; then
            NV_DRV="$(pick_nvidia_driver_pkg || true)"
            [ -n "$NV_DRV" ] && GPU_PKGS+=("$NV_DRV")
        fi
        if [ "$CHOSEN_GPU" = "NVIDIA_HYBRID" ]; then
            GPU_PKGS+=(mesa vulkan-radeon)
            [ "$HAS_MULTILIB" = true ] && GPU_PKGS+=(lib32-mesa lib32-vulkan-radeon)
        fi
        ;;
    AMD_ONLY)
        GPU_PKGS+=(mesa vulkan-radeon)
        [ "$HAS_MULTILIB" = true ] && GPU_PKGS+=(lib32-mesa lib32-vulkan-radeon)
        ;;
    INTEL_ONLY)
        GPU_PKGS+=(mesa vulkan-intel intel-media-driver libva-intel-driver)
        ;;
    VM)
        GPU_PKGS+=(mesa xf86-video-vmware)
        ;;
    *)
        # Auto fallback
        if [ "$HAS_NVIDIA" = true ]; then
            GPU_PKGS+=(nvidia-utils egl-wayland)
            [ "$HAS_MULTILIB" = true ] && GPU_PKGS+=(lib32-nvidia-utils)
            if ! has_nvidia_kernel_driver; then
                NV_DRV="$(pick_nvidia_driver_pkg || true)"
                [ -n "$NV_DRV" ] && GPU_PKGS+=("$NV_DRV")
            fi
        fi
        if [ "$HAS_AMD_GPU" = true ]; then
            GPU_PKGS+=(mesa vulkan-radeon)
            [ "$HAS_MULTILIB" = true ] && GPU_PKGS+=(lib32-mesa lib32-vulkan-radeon)
        fi
        if [ "$HAS_INTEL_GPU" = true ]; then
            GPU_PKGS+=(mesa vulkan-intel intel-media-driver)
        fi
        ;;
esac

if [ ${#GPU_PKGS[@]} -gt 0 ]; then
    # Ensure kernel headers exist when installing DKMS drivers (Arch Minimal TTY / Manjaro / CachyOS)
    if printf '%s\n' "${GPU_PKGS[@]}" | grep -qE '^nvidia(-open)?-dkms$' && [ ! -d "/lib/modules/$(uname -r)/build" ]; then
        if [ "$DISTRO_ID" = "manjaro" ]; then
            K_HDR="linux$(uname -r | awk -F. '{print $1$2}')-headers"
            pacman -Si "$K_HDR" >/dev/null 2>&1 && GPU_PKGS+=("$K_HDR")
        else
            for kpkg in linux-cachyos-headers linux-zen-headers linux-lts-headers linux-headers; do
                local_base="${kpkg%-headers}"
                if pacman -Qq "$local_base" >/dev/null 2>&1; then
                    GPU_PKGS+=("$kpkg")
                fi
            done
        fi
    fi
    # Filter only packages present in configured repos so renamed/unavailable packages never abort install
    VALID_GPU_PKGS=()
    for _gp in "${GPU_PKGS[@]}"; do
        if pacman -Si "$_gp" >/dev/null 2>&1; then
            VALID_GPU_PKGS+=("$_gp")
        else
            warn "Pacote de vídeo '$_gp' indisponível nos repositórios atuais — ignorando."
        fi
    done
    [ ${#VALID_GPU_PKGS[@]} -gt 0 ] && pacman_install "${VALID_GPU_PKGS[@]}"
fi

# 7. Desktop System Stack (Minimal vs Full)
info "[4/6] Instalando pilha gráfica (${INSTALL_PROFILE^^} • ${BUILD_MODE})..."
if [ "$INSTALL_PROFILE" = "minimal" ]; then
    SYSTEM_STACK=(
        hyprland
        pam
        xdg-desktop-portal-hyprland
        polkit
        pipewire
        pipewire-pulse
        wireplumber
        playerctl
        ttf-jetbrains-mono-nerd
        noto-fonts
        kitty
        fish
        awww
        cliphist
        wl-clipboard
        brightnessctl
        libnotify
        7zip
        gvfs
        udisks2
        fuse2
        gtk4
        gtk4-layer-shell
        adw-gtk-theme
    )
else
    SYSTEM_STACK=(
        # Compositor & Portals
        hyprland
        pam
        xdg-desktop-portal-hyprland
        xdg-desktop-portal-gtk
        qt5-wayland
        qt6-wayland
        polkit

        # Audio Engine (pipewire-jack is added conditionally below if no `jack` provider like CachyOS jack2 exists)
        pipewire
        pipewire-pulse
        pipewire-alsa
        wireplumber
        playerctl

        # Nerd Fonts, Icons & 48-Theme Typography Suite (official Arch extra)
        ttf-jetbrains-mono-nerd
        ttf-meslo-nerd
        noto-fonts
        noto-fonts-cjk
        noto-fonts-emoji
        otf-font-awesome
        inter-font
        ttf-space-mono-nerd
        ttf-nunito
        adobe-source-serif-fonts
        ttf-atkinson-hyperlegible
        ttf-montserrat
        ttf-lato
        ttf-eurof
        adobe-source-sans-fonts
        ttf-cascadia-code
        ttf-liberation
        ttf-terminus-nerd
        ttf-opensans
        ttf-roboto
        ttf-fira-mono
        ttf-inconsolata
        ttf-fantasque-sans-mono
        ttf-cormorant
        ttf-linux-libertine
        ttf-anonymous-pro
        ttf-fira-sans
        ttf-mononoki-nerd
        ttf-ubuntu-font-family
        adobe-source-code-pro-fonts
        ttf-fira-code
        ttf-crimson-pro
        ttf-gentium-plus
        ttf-hack
        otf-ipaexfont
        ttf-iawriter-nerd
        otf-geist-mono-nerd
        ttf-caladea
        otf-junicode
        otf-overpass
        ttf-ibm-plex
        ttf-arimo-nerd
        ttf-3270-nerd
        ttf-charis
        ttf-carlito
        ttf-0xproto-nerd
        ttf-bigblueterminal-nerd
        otf-commit-mono-nerd
        otf-hasklig-nerd
        otf-hermit-nerd
        ttf-victor-mono-nerd
        ttf-d2coding-nerd
        otf-monaspace
        ttf-go-nerd
        otf-libertinus

        # Desktop Apps (bound in variables.lua — gerenciador de arquivos é o soberano-files-rs nativo)
        firefox
        gnome-text-editor

        # Soberano Files Runtime Backends (AES-256 7z/volumes, montagem USB/SFTP/SMB, AppImage)
        7zip
        gvfs
        gvfs-smb
        udisks2
        fuse2

        # Utilities & Shell Stack
        kitty
        btop
        fastfetch
        fish
        awww
        cliphist
        wl-clipboard
        brightnessctl
        libnotify
        imagemagick
        gtk4
        gtk4-layer-shell
        adw-gtk-theme
    )

    # Respect an existing JACK provider (CachyOS ships jack2 by default; requesting
    # pipewire-jack under pacman --noconfirm aborts because it conflicts with jack2).
    if ! pacman -T jack >/dev/null 2>&1; then
        SYSTEM_STACK+=(pipewire-jack)
    else
        info "Provedor JACK já presente no sistema (ex.: jack2 no CachyOS) — mantendo sem conflito."
    fi

    if [ "$INSTALL_GAMING" = true ]; then
        info "Adicionando suite Gamer (Steam, Gamemode, Mangohud)..."
        SYSTEM_STACK+=(gamemode mangohud)
        if [ "$HAS_MULTILIB" = true ]; then
            SYSTEM_STACK+=(steam lib32-gamemode lib32-mangohud)
        else
            warn "Repositório [multilib] desativado no /etc/pacman.conf — habilite [multilib] para instalar Steam e pacotes lib32."
        fi
    fi
fi

# Respect rustup if already installed (rust and rustup conflict under --noconfirm)
if ! pacman -T rust >/dev/null 2>&1; then
    SYSTEM_STACK+=(rust)
else
    info "Toolchain Rust já satisfeita (ex.: rustup) — mantendo sem conflito."
fi

# Native WGSL greeter + TUI fallback when requested (clean installs without existing DM)
if [ "$INSTALL_GREETD" = true ]; then
    SYSTEM_STACK+=(greetd greetd-tuigreet)
fi

# Migrate legacy mutually-exclusive audio daemons that conflict without `Replaces` under --noconfirm
if pacman -Qq pulseaudio >/dev/null 2>&1; then
    warn "pulseaudio legado detectado — migrando para pipewire-pulse sem conflito..."
    sudo pacman -Rdd --noconfirm pulseaudio pulseaudio-alsa pulseaudio-bluetooth pulseaudio-jack >/dev/null 2>&1 || true
fi
if pacman -Qq pipewire-media-session >/dev/null 2>&1; then
    warn "pipewire-media-session legado detectado — migrando para wireplumber..."
    sudo pacman -Rdd --noconfirm pipewire-media-session >/dev/null 2>&1 || true
fi

# Install dependencies needed before compiling desktop core from source
pacman_install "${SYSTEM_STACK[@]}"

# 8. AUR & Maximum Native Source Compilation
info "[5/6] Configurando Soberano Shell (Rust) e Matugen (${BUILD_MODE})..."
if [ "$BUILD_MODE" = "source" ]; then
    info "Modo Compilação Máxima ativo: compilando Matugen e núcleo selecionado na máquina ($CPU_ARCH)..."
    # Matugen from official extra/AUR source or fallback
    if [ -x "$DOTFILES_DIR/scripts/soberano-sysup-run.sh" ]; then
        bash "$DOTFILES_DIR/scripts/soberano-sysup-run.sh" --bootstrap-source "${INSTALL_PROFILE}" || true
    fi
    # Matugen from source or official repo fallback
    if ! command -v matugen >/dev/null 2>&1; then
        $AUR_CMD -S --needed --noconfirm matugen || sudo pacman -S --needed --noconfirm matugen || $AUR_CMD -S --needed --noconfirm matugen-bin
    fi
    if [ "$INSTALL_LIVEWALLPAPER" = true ]; then
        info "Instalando Wallpaper Engine direto do repositório upstream (GitHub)..."
        $AUR_CMD -S --needed --noconfirm linux-wallpaperengine-git || warn "Falha opcional ao instalar linux-wallpaperengine-git — wallpapers estáticos awww continuam funcionando."
    fi
else
    AUR_PKGS=()
    if pacman -Si matugen >/dev/null 2>&1; then
        sudo pacman -S --needed --noconfirm matugen || AUR_PKGS+=(matugen-bin)
    else
        AUR_PKGS+=(matugen-bin)
    fi
    if [ ${#AUR_PKGS[@]} -gt 0 ]; then
        $AUR_CMD -S --needed --noconfirm "${AUR_PKGS[@]}"
    fi
    if [ "$INSTALL_LIVEWALLPAPER" = true ]; then
        info "Instalando Wallpaper Engine opcional direto do GitHub (sem proxy lento)..."
        $AUR_CMD -S --needed --noconfirm linux-wallpaperengine-git || warn "Falha opcional ao instalar linux-wallpaperengine-git — wallpapers estáticos awww continuam funcionando."
    fi
fi

# Persist installation & compilation preferences for soberano-sysup / soberano-update
case "$BUILD_MODE" in
    source)  _sysup_default_mode="source" ;;
    partial) _sysup_default_mode="aur" ;;
    *)       _sysup_default_mode="fast" ;;
esac
mkdir -p "$CONFIG_DIR/soberano"
cat > "$CONFIG_DIR/soberano/system.conf" << CONF_EOF
# Soberano System Profile & Build Configuration
INSTALL_PROFILE="$INSTALL_PROFILE"
BUILD_MODE="$BUILD_MODE"
SYSUP_DEFAULT_MODE="$_sysup_default_mode"
SYSUP_REBUILD_SCOPE="$([ "$INSTALL_PROFILE" = "minimal" ] && echo "desktop" || echo "desktop")"
AUTO_UPDATE_MODE="$([ "$INSTALL_AUTOUPDATE" = true ] && echo "periodic" || echo "manual")"
AUTO_UPDATE_TIME="04:00"
AUTO_UPDATE_NOTIFY_SYS="true"
CPU_ARCH="$CPU_ARCH"
HOST_ARCH="$HOST_ARCH"
SAFE_JOBS="$SAFE_JOBS"
CONF_EOF

# 9. Hardware Configuration Layer (`config/hardware.lua`)
info "[6/6] Gerando diretivas de hardware personalizadas..."
mkdir -p "$DOTFILES_DIR/config/hypr/config"
HW_LUA="$DOTFILES_DIR/config/hypr/config/hardware.lua"

# Detect system keyboard layout (localectl X11 Layout -> vconsole KEYMAP -> fallback "us")
DETECTED_KB_LAYOUT="us"
if command -v localectl >/dev/null 2>&1; then
    _x11_kb=$(localectl status 2>/dev/null | awk -F': ' '/X11 Layout/ {print $2; exit}' | xargs)
    [ -n "$_x11_kb" ] && DETECTED_KB_LAYOUT="$_x11_kb"
fi
if [ "$DETECTED_KB_LAYOUT" = "us" ] && [ -f /etc/vconsole.conf ]; then
    _vc_kb=$(sed -n 's/^KEYMAP=//p' /etc/vconsole.conf 2>/dev/null | tr -d '"' | head -1)
    case "$_vc_kb" in
        br*|abnt*) DETECTED_KB_LAYOUT="br" ;;
        pt*)       DETECTED_KB_LAYOUT="pt" ;;
        es*)       DETECTED_KB_LAYOUT="es" ;;
        fr*)       DETECTED_KB_LAYOUT="fr" ;;
        de*)       DETECTED_KB_LAYOUT="de" ;;
    esac
fi

cat > "$HW_LUA" << LUA_EOF
-- ==============================================================================
-- Soberano Hyprland - Hardware Adaptation Layer
-- Auto-generated by install.sh based on detected GPU and chassis
-- ==============================================================================

-- Auto-detected Keyboard Layout (used by inputs.lua)
KB_LAYOUT = "${DETECTED_KB_LAYOUT}"

-- Universal Wayland Environment
hl.env("XDG_CURRENT_DESKTOP", "Hyprland")
hl.env("XDG_SESSION_TYPE", "wayland")
hl.env("XDG_SESSION_DESKTOP", "Hyprland")
hl.env("QT_QPA_PLATFORM", "wayland;xcb")
hl.env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
hl.env("QT_AUTO_SCREEN_SCALE_FACTOR", "1")
hl.env("GDK_BACKEND", "wayland,x11,*")
hl.env("SDL_VIDEODRIVER", "wayland")
hl.env("CLUTTER_BACKEND", "wayland")
hl.env("MOZ_ENABLE_WAYLAND", "1")
hl.env("ELECTRON_OZONE_PLATFORM_HINT", "auto")

-- Universal Display Auto-Configuration (Plug & Play on any monitor)
hl.monitor({
    output   = "",
    mode     = "preferred",
    position = "auto",
    scale    = "1",
})
LUA_EOF

if [ "$HAS_NVIDIA" = true ] || [[ "$CHOSEN_GPU" =~ NVIDIA ]]; then
    cat >> "$HW_LUA" << LUA_EOF

-- Dedicated NVIDIA Environment & Renderer
hl.env("LIBVA_DRIVER_NAME", "nvidia")
hl.env("__GLX_VENDOR_LIBRARY_NAME", "nvidia")
hl.env("NVD_BACKEND", "direct")
hl.config({
    cursor = {
        no_hardware_cursors = 2,
    }
})
LUA_EOF
fi

if [ "$IS_VM" = true ] || [ "$CHOSEN_GPU" = "VM" ]; then
    cat >> "$HW_LUA" << LUA_EOF

-- Virtualized Display Cursor Safety (prevents QEMU/VirGL HW cursor SEGV)
hl.config({
    cursor = {
        no_hardware_cursors = 1,
    }
})
LUA_EOF
fi

if [ "$HAS_AMD_GPU" = true ] && [ "$HAS_NVIDIA" = false ]; then
    cat >> "$HW_LUA" << LUA_EOF

-- AMD Radeon Environment
hl.env("LIBVA_DRIVER_NAME", "radeonsi")
hl.env("VDPAU_DRIVER", "radeonsi")
LUA_EOF
fi

if [ "$HAS_INTEL_GPU" = true ] && [ "$HAS_NVIDIA" = false ]; then
    cat >> "$HW_LUA" << LUA_EOF

-- Intel Graphics Environment
hl.env("LIBVA_DRIVER_NAME", "iHD")
LUA_EOF
fi

if [ "$ENABLE_TOUCHPAD" = true ]; then
    cat >> "$HW_LUA" << LUA_EOF

-- Laptop Touchpad Settings (Gestures use Hyprland 0.51+ hl.gesture in inputs.lua)
hl.config({
    input = {
        touchpad = {
            natural_scroll = true,
            tap_to_click = true,
            disable_while_typing = true,
        }
    },
})
LUA_EOF
fi

success "hardware.lua gerado com sucesso!"

# 9.9 Persist optional module choices BEFORE tools/build.sh so disabled modules are never built
if [ "$DRY_RUN" != true ] && [ -f "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" ]; then
    chmod +x "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" 2>/dev/null || true
    if [ "$INSTALL_SOBERANO_STEAM" = true ]; then
        bash "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" enable || true
    else
        bash "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" disable || true
    fi
fi
if [ "$DRY_RUN" != true ] && [ -f "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" ]; then
    chmod +x "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" 2>/dev/null || true
    if [ "$INSTALL_EAC_SANDBOX" = true ]; then
        bash "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" enable || true
    else
        bash "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" disable || true
    fi
fi

# 10. Native Tool Suite Compilation (Rust + GTK4 Layer-Shell)
if [ -f "$DOTFILES_DIR/tools/build.sh" ]; then
    if [ "$BUILD_MODE" = "source" ] || [ "$BUILD_MODE" = "partial" ]; then
        info "Compilando a suíte nativa Rust otimizada para o processador do cliente ($CPU_ARCH)..."
        bash "$DOTFILES_DIR/tools/build.sh" --force --clean || warn "Compilação de ferramentas retornou aviso, utilizando binários existentes."
    else
        info "Verificando a suíte nativa Rust portátil (recompilando apenas se incompatível com esta CPU/arquitetura)..."
        bash "$DOTFILES_DIR/tools/build.sh" --if-broken --clean || warn "Verificação de ferramentas retornou aviso, utilizando binários existentes."
    fi
fi

# 10a. Soberano Lock: serviço PAM dedicado (/etc/pam.d/soberano-lock)
# pam_unix + pam_faillock, sem pam_systemd_home (que adiciona ~30s de timeout quando o homed está inativo).
if [ "$DRY_RUN" != true ]; then
    info "Instalando serviço PAM /etc/pam.d/soberano-lock..."
    sudo tee /etc/pam.d/soberano-lock >/dev/null << 'PAM_EOF'
# Soberano Lock — instalado pelo install.sh
auth       required                    pam_faillock.so  preauth
auth       [success=1 default=bad]     pam_unix.so      try_first_pass nullok
auth       [default=die]               pam_faillock.so  authfail
auth       optional                    pam_permit.so
auth       required                    pam_faillock.so  authsucc
account    required                    pam_unix.so
PAM_EOF
    sudo chmod 0644 /etc/pam.d/soberano-lock
fi

# 10b. Hardened Root Power Helper & Wildcard-Free Sudoers Rule
if [ "$DRY_RUN" != true ] && [ -x "$DOTFILES_DIR/scripts/soberano-power-rs" ]; then
    info "Instalando helper privilegiado de energia (/usr/local/libexec/soberano-power-helper)..."
    sudo mkdir -p /usr/local/libexec
    sudo install -o root -g root -m 0755 \
        "$DOTFILES_DIR/scripts/soberano-power-rs" \
        /usr/local/libexec/soberano-power-helper
    TMP_SUDOERS=$(mktemp)
    cat > "$TMP_SUDOERS" << 'SUDOERS_EOF'
# Soberano Power & GameMode Helper (root-owned binary, zero wildcards)
# Installed by install.sh — permits ONLY the 6 fixed hardware tuning profiles.
%wheel ALL=(root) NOPASSWD: /usr/local/libexec/soberano-power-helper --apply-hw eco, /usr/local/libexec/soberano-power-helper --apply-hw balanced, /usr/local/libexec/soberano-power-helper --apply-hw compute, /usr/local/libexec/soberano-power-helper --apply-hw game-on, /usr/local/libexec/soberano-power-helper --apply-hw game-off, /usr/local/libexec/soberano-power-helper --apply-hw game-off-eco
SUDOERS_EOF
    chmod 0440 "$TMP_SUDOERS"
    if sudo visudo -cf "$TMP_SUDOERS" >/dev/null 2>&1; then
        sudo install -o root -g root -m 0440 "$TMP_SUDOERS" /etc/sudoers.d/50-soberano-power
        success "Regra sudoers segura instalada em /etc/sudoers.d/50-soberano-power (validada com visudo)."
    else
        warn "Validação visudo falhou — /etc/sudoers.d/50-soberano-power não foi instalado."
    fi
    rm -f "$TMP_SUDOERS"
fi

if [ "$DRY_RUN" != true ] && [ "$CLI_ENABLE_HIBERNATE" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-power-rs" ]; then
    info "Configurando hibernação segura (--enable-hibernate)..."
    sudo "$DOTFILES_DIR/scripts/soberano-power-rs" --hibernate-setup || warn "Configuração de hibernação retornou aviso."
fi

# 11. Symlinks & Permissions
info "Vinculando diretórios em ${CONFIG_DIR}..."
mkdir -p "$CONFIG_DIR" "$CONFIG_DIR/gtk-3.0" "$CONFIG_DIR/gtk-4.0" "$HOME/.local/bin" "$CONFIG_DIR/systemd/user"
if [ "$DRY_RUN" != true ]; then
    GTK_THEME_TARGET="Adwaita-dark"
    if [ -d "/usr/share/themes/adw-gtk3-dark" ] || [ -d "$HOME/.local/share/themes/adw-gtk3-dark" ]; then
        GTK_THEME_TARGET="adw-gtk3-dark"
    fi
    for _gver in gtk-3.0 gtk-4.0; do
        _gcss="$CONFIG_DIR/$_gver/gtk.css"
        if [ ! -f "$_gcss" ]; then
            printf '@import url("colors.css");\n' > "$_gcss"
        elif ! grep -q 'colors\.css' "$_gcss" 2>/dev/null; then
            _tmp_gcss="$(mktemp)"
            printf '@import url("colors.css");\n' > "$_tmp_gcss"
            cat "$_gcss" >> "$_tmp_gcss"
            mv -f "$_tmp_gcss" "$_gcss"
        fi
        _gini="$CONFIG_DIR/$_gver/settings.ini"
        if [ ! -f "$_gini" ]; then
            printf '[Settings]\ngtk-application-prefer-dark-theme=1\ngtk-theme-name=%s\n' "$GTK_THEME_TARGET" > "$_gini"
        else
            grep -q '^\[Settings\]' "$_gini" || sed -i '1i [Settings]' "$_gini"
            if grep -q '^gtk-application-prefer-dark-theme=' "$_gini"; then
                sed -i 's/^gtk-application-prefer-dark-theme=.*/gtk-application-prefer-dark-theme=1/' "$_gini"
            else
                printf 'gtk-application-prefer-dark-theme=1\n' >> "$_gini"
            fi
            if grep -q '^gtk-theme-name=' "$_gini"; then
                sed -i "s/^gtk-theme-name=Adwaita$/gtk-theme-name=${GTK_THEME_TARGET}/" "$_gini"
                sed -i "s/^gtk-theme-name=$/gtk-theme-name=${GTK_THEME_TARGET}/" "$_gini"
            else
                printf 'gtk-theme-name=%s\n' "$GTK_THEME_TARGET" >> "$_gini"
            fi
        fi
    done
    if command -v gsettings >/dev/null 2>&1; then
        gsettings set org.gnome.desktop.interface color-scheme 'prefer-dark' >/dev/null 2>&1 || true
        gsettings set org.gnome.desktop.interface gtk-theme "$GTK_THEME_TARGET" >/dev/null 2>&1 || true
    fi
    if [ "$DRY_RUN" != true ]; then
        mkdir -p "$HOME/.local/share/applications"
        cat > "$HOME/.local/share/applications/soberano-files.desktop" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Files
GenericName=Gerenciador de Arquivos
Comment=Gerenciador de arquivos nativo em Rust + GTK4 do projeto Soberano
Exec=${DOTFILES_DIR}/scripts/soberano-files-rs %U
Icon=system-file-manager
Terminal=false
Categories=System;FileTools;FileManager;
MimeType=inode/directory;
Keywords=arquivos;pastas;files;explorer;nemo;soberano;
DESKTOP_EOF
        cat > "$HOME/.local/share/applications/soberano-welcome.desktop" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Welcome
GenericName=Apresentação do Sistema
Comment=Tour interativo do projeto Soberano, arquitetura de pastas e atalhos essenciais
Exec=${DOTFILES_DIR}/scripts/soberano-welcome-rs
Icon=help-about
Terminal=false
Categories=System;Documentation;Settings;
Keywords=welcome;boas-vindas;tour;apresentacao;pastas;arquitetura;guia;soberano;beastie;
DESKTOP_EOF
        cat > "$HOME/.local/share/applications/soberano-bigpicture.desktop" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Big Picture
GenericName=Modo Console 10-foot Steam
Comment=Interface de console nativa em Rust + GTK4 com suporte a controle, 4 layouts, 12 materiais e Modo Console Puro
Exec=${DOTFILES_DIR}/scripts/soberano-bigpicture-rs
Icon=input-gaming
Terminal=false
Categories=Game;Amusement;
Keywords=bigpicture;console;steam;jogos;games;gamepad;controle;soberano;
DESKTOP_EOF
    fi
    if command -v xdg-mime >/dev/null 2>&1; then
        _cur_dir_mime="$(xdg-mime query default inode/directory 2>/dev/null || true)"
        if [ -f "$HOME/.local/share/applications/soberano-files.desktop" ]; then
            if [ -z "$_cur_dir_mime" ] || [ "$_cur_dir_mime" = "kitty-open.desktop" ] || [ "$_cur_dir_mime" = "nemo.desktop" ]; then
                xdg-mime default soberano-files.desktop inode/directory >/dev/null 2>&1 || true
            fi
        elif [ -f /usr/share/applications/nemo.desktop ]; then
            if [ -z "$_cur_dir_mime" ] || [ "$_cur_dir_mime" = "kitty-open.desktop" ]; then
                xdg-mime default nemo.desktop inode/directory >/dev/null 2>&1 || true
            fi
        fi
    fi
fi
chmod +x "$DOTFILES_DIR"/scripts/*.sh "$DOTFILES_DIR"/scripts/*-rs "$DOTFILES_DIR/tools/build.sh" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-update.sh" "$HOME/.local/bin/soberano-update"
ln -sfn "$DOTFILES_DIR/scripts/soberano-doctor.sh" "$HOME/.local/bin/soberano-doctor" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-theme.sh" "$HOME/.local/bin/soberano-theme"
ln -sfn "$DOTFILES_DIR/scripts/soberano-sound-ctl.sh" "$HOME/.local/bin/soberano-sounds" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-power-profile.sh" "$HOME/.local/bin/soberano-power-profile"
ln -sfn "$DOTFILES_DIR/scripts/display-picker-rs" "$HOME/.local/bin/display-picker-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/display-picker-rs" "$HOME/.local/bin/soberano-monitors" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/display-picker-rs" "$HOME/.local/bin/monitor-select" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/wallpaper-picker-rs" "$HOME/.local/bin/wallpaper-picker-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-cockpit-bar-rs" "$HOME/.local/bin/soberano-cockpit-bar-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-draft-ruler-rs" "$HOME/.local/bin/soberano-draft-ruler-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-theme-hud-rs" "$HOME/.local/bin/soberano-theme-hud-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-theme-rs" "$HOME/.local/bin/soberano-theme-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-livewallpaper.sh" "$HOME/.local/bin/soberano-livewallpaper" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-livewallpaper.sh" "$HOME/.local/bin/livewallpaper" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-hardware-menu-rs" "$HOME/.local/bin/soberano-hardware-menu" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-dashboard-rs" "$HOME/.local/bin/soberano-dashboard" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-cursors-gen-rs" "$HOME/.local/bin/soberano-cursors-gen-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-sysup-rs" "$HOME/.local/bin/soberano-sysup" 2>/dev/null || true
if [ "$DRY_RUN" != true ]; then
    mkdir -p "$HOME/.local/share/applications"
    cat > "$HOME/.local/share/applications/soberano-sysup.desktop" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Update
GenericName=Central de Atualizações
Comment=Atualizações do sistema e do projeto Soberano, compilação nativa e modo autônomo
Exec=${DOTFILES_DIR}/scripts/soberano-sysup-rs
Icon=system-software-update
Terminal=false
Categories=System;Settings;
Keywords=update;upgrade;sysup;pacman;aur;soberano;atualizar;autonomo;
DESKTOP_EOF
fi
ln -sfn "$DOTFILES_DIR/scripts/soberano-power-rs" "$HOME/.local/bin/soberano-power-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-power-rs" "$HOME/.local/bin/soberano-power" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-sounds-gen-rs" "$HOME/.local/bin/soberano-sounds-gen-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-sounds-gen-rs" "$HOME/.local/bin/soberano-sounds-gen" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-lock-rs" "$HOME/.local/bin/soberano-lock-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-lock-rs" "$HOME/.local/bin/soberano-lock" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-lock-rs" "$HOME/.local/bin/soberano-greeter" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-overview-rs" "$HOME/.local/bin/soberano-switcher" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-launcher-rs" "$HOME/.local/bin/soberano-launcher-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-launcher-rs" "$HOME/.local/bin/soberano-launcher" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-shot-rs" "$HOME/.local/bin/soberano-shot-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-shot-rs" "$HOME/.local/bin/soberano-shot" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-polkit-rs" "$HOME/.local/bin/soberano-polkit-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-polkit-rs" "$HOME/.local/bin/soberano-polkit" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-polkitd" "$HOME/.local/bin/soberano-polkitd" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" "$HOME/.local/bin/soberano-setup-greeter" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-session-rs" "$HOME/.local/bin/soberano-session-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-session-rs" "$HOME/.local/bin/soberano-session" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-bar-rs" "$HOME/.local/bin/soberano-bar-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-bar-rs" "$HOME/.local/bin/soberano-bar" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-files-rs" "$HOME/.local/bin/soberano-files-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-files-rs" "$HOME/.local/bin/soberano-files" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-welcome-rs" "$HOME/.local/bin/soberano-welcome-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-welcome-rs" "$HOME/.local/bin/soberano-welcome" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-bigpicture-rs" "$HOME/.local/bin/soberano-bigpicture-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-bigpicture-rs" "$HOME/.local/bin/soberano-bigpicture" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-bigpicture-session" "$HOME/.local/bin/soberano-bigpicture-session" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-audiod-rs" "$HOME/.local/bin/soberano-audiod-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-audiod" "$HOME/.local/bin/soberano-audiod" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-audiod-rs" "$HOME/.local/bin/soberano-audio" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-sysup-run.sh" "$HOME/.local/bin/soberano-sysup-run" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" "$HOME/.local/bin/soberano-cleanup-legacy" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-cleanup-orphans.sh" "$HOME/.local/bin/soberano-cleanup-orphans" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/ScreenShot.sh" "$HOME/.local/bin/soberano-screenshot" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/ScreenShot.sh" "$HOME/.local/bin/screenshot" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-overview.sh" "$HOME/.local/bin/soberano-overview" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-cleanup-quickshell.sh" "$HOME/.local/bin/soberano-cleanup-quickshell" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-migrate.sh" "$HOME/.local/bin/soberano-migrate" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" "$HOME/.local/bin/soberano-steam-feature" 2>/dev/null || true
if [ "$DRY_RUN" != true ] && [ -x "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" ]; then
    bash "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" apply 2>/dev/null || true
fi
ln -sfn "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" "$HOME/.local/bin/soberano-eac-feature" 2>/dev/null || true
if [ "$DRY_RUN" != true ] && [ -x "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" ]; then
    bash "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" apply 2>/dev/null || true
fi
while IFS= read -r -d '' unit; do
    rel_unit="${unit#"$DOTFILES_DIR/config/systemd/user/"}"
    dst_unit="$CONFIG_DIR/systemd/user/$rel_unit"
    mkdir -p "$(dirname "$dst_unit")"
    tmp_unit="$(mktemp)"
    sed "s|%h/dotfiles|${DOTFILES_DIR}|g" "$unit" > "$tmp_unit"
    rm -f "$dst_unit"
    mv -f "$tmp_unit" "$dst_unit"
done < <(find "$DOTFILES_DIR/config/systemd/user" -type f -print0)

PIPEWIRE_DROPIN_SRC="$DOTFILES_DIR/config/pipewire/pipewire.conf.d/50-soberano-lowlatency.conf"
if [ "$DRY_RUN" != true ] && [ -f "$PIPEWIRE_DROPIN_SRC" ]; then
    mkdir -p "$CONFIG_DIR/pipewire/pipewire.conf.d"
    cp -f "$PIPEWIRE_DROPIN_SRC" "$CONFIG_DIR/pipewire/pipewire.conf.d/50-soberano-lowlatency.conf"
fi

CONFIGS=(
    hypr
    wayle
    matugen
    fuzzel
    kitty
    btop
    fastfetch
    fish
    swappy
)

for dir in "${CONFIGS[@]}"; do
    target="${CONFIG_DIR}/${dir}"
    expected_src="$(readlink -f "${DOTFILES_DIR}/config/${dir}" 2>/dev/null || echo "${DOTFILES_DIR}/config/${dir}")"
    if [ -L "$target" ]; then
        cur_src="$(readlink -f "$target" 2>/dev/null || true)"
        if [ "$cur_src" != "$expected_src" ]; then
            mv "$target" "${target}.bak.$(date +%s)"
        fi
    elif [ -e "$target" ]; then
        mv "$target" "${target}.bak.$(date +%s)"
    fi
    rm -f "$target"
    ln -sfnT "${DOTFILES_DIR}/config/${dir}" "$target"
    printf "   ${C_CYAN}→${C_RESET} %s -> %s\n" "$target" "${DOTFILES_DIR}/config/${dir}"
done

# Config padrão do Soberano Lock: aponta para o serviço PAM dedicado instalado acima.
if [ "$DRY_RUN" != true ] && [ ! -f "${CONFIG_DIR}/soberano-lock/config.toml" ]; then
    mkdir -p "${CONFIG_DIR}/soberano-lock"
    cat > "${CONFIG_DIR}/soberano-lock/config.toml" << 'LOCKCFG_EOF'
# Gerado pelo install.sh — todas as chaves são opcionais (veja
# `soberano-lock --print-default-config` ou tools/soberano-lock-rs/config.example.toml).
[profile]
theme = "auto"

[auth]
service = "soberano-lock"
LOCKCFG_EOF
fi

# Config padrão do Soberano Audio: config global + cena inicial (nunca sobrescreve).
if [ "$DRY_RUN" != true ] && [ ! -f "${CONFIG_DIR}/soberano/audio/config.toml" ] \
    && [ -f "$DOTFILES_DIR/tools/soberano-audiod-rs/config.example.toml" ]; then
    mkdir -p "${CONFIG_DIR}/soberano/audio/scenes"
    cp "$DOTFILES_DIR/tools/soberano-audiod-rs/config.example.toml" "${CONFIG_DIR}/soberano/audio/config.toml"
fi
if [ "$DRY_RUN" != true ] && [ ! -f "${CONFIG_DIR}/soberano/audio/scenes/default.toml" ] \
    && [ -f "$DOTFILES_DIR/tools/soberano-audiod-rs/scenes/default.toml" ]; then
    mkdir -p "${CONFIG_DIR}/soberano/audio/scenes"
    cp "$DOTFILES_DIR/tools/soberano-audiod-rs/scenes/default.toml" "${CONFIG_DIR}/soberano/audio/scenes/default.toml"
fi

# 10.1 Pacotes legados aposentados pela suíte nativa em Rust do Soberano
if [ "$DRY_RUN" != true ] && command -v pacman >/dev/null 2>&1; then
    if [ -x "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" ]; then
        if [ "$INTERACTIVE" = true ]; then
            _legacy_list="$(bash "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" --list 2>/dev/null || true)"
            if [ -n "$_legacy_list" ]; then
                info "Pacotes legados substituídos pela suíte Rust do Soberano detectados."
                bash "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" --only all || true
            fi
        else
            # Em modo --auto, remove somente legados sem dependentes (Required By: None) cujo substituto Rust foi validado
            bash "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" --only all --yes >/dev/null 2>&1 || true
        fi
    elif [ "$INTERACTIVE" = true ] && pacman -Qq quickshell >/dev/null 2>&1; then
        info "O overview agora é nativo; o Quickshell não é mais necessário."
        bash "$DOTFILES_DIR/scripts/soberano-cleanup-quickshell.sh" || true
    fi
fi

# 10.2 Multi-User & Multi-Hardware Sanitization
info "Sanitizando caminhos para o usuário atual ($USER)..."
sed -i "s|/home/[^/]*/dotfiles|${DOTFILES_DIR}|g" "${DOTFILES_DIR}/config/wayle/config.toml" 2>/dev/null || true
sed -i "s|/home/[^/]*/\.local/bin|${HOME}/.local/bin|g" "${DOTFILES_DIR}/config/fish/config.fish" 2>/dev/null || true
if [ -f "${DOTFILES_DIR}/config/fish/fish_variables" ]; then
    sed -i "s|/home/[^/]*/|${HOME}/|g" "${DOTFILES_DIR}/config/fish/fish_variables" 2>/dev/null || true
fi

# 10.2 Precompiled Binaries Architecture Compatibility Check
info "Verificando compatibilidade dos binários compilados na CPU..."
_CHECK_BINS=(wallpaper-picker-rs display-picker-rs soberano-cockpit-bar-rs soberano-draft-ruler-rs soberano-theme-hud-rs soberano-theme-rs soberano-overview-rs soberano-soundd-rs soberano-keybinds-rs soberano-hardware-menu-rs soberano-wallpaper-watcher-rs soberano-dashboard-rs soberano-cursors-gen-rs soberano-sysup-rs soberano-power-rs soberano-sounds-gen-rs soberano-lock-rs soberano-audiod-rs soberano-audiod soberano-launcher-rs soberano-shot-rs soberano-polkit-rs soberano-polkitd soberano-session-rs soberano-bar-rs soberano-files-rs soberano-welcome-rs soberano-bigpicture-rs)
if [ "$INSTALL_SOBERANO_STEAM" = true ]; then
    _CHECK_BINS+=(soberano-steam-rs)
fi
if [ "$INSTALL_EAC_SANDBOX" = true ]; then
    _CHECK_BINS+=(soberano-eac-sandbox soberano-eac-helper)
fi
for bin_name in "${_CHECK_BINS[@]}"; do
    bin_path="$DOTFILES_DIR/scripts/$bin_name"
    if [ -x "$bin_path" ]; then
        rc=0
        WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$bin_path" --help >/dev/null 2>&1 || rc=$?
        if [ $rc -eq 126 ] || [ $rc -eq 127 ] || [ $rc -eq 132 ] || [ $rc -eq 139 ]; then
            warn "Binário $bin_name é incompatível com as instruções da CPU atual (exit $rc)."
            warn "Recomenda-se compilar com 'cargo build --release' caso utilize uma CPU legada sem suporte a AVX2."
        fi
    fi
done

# 11. Portabilidade do estado do Wayle
# O config.toml versionado carrega caminhos absolutos da máquina do mantenedor.
# Reescreve para o diretório desta instalação e, se o wallpaper apontar para
# arquivo inexistente (instalação nova em outro HOME), cai no primeiro da coleção.
WAYLE_CFG="$DOTFILES_DIR/config/wayle/config.toml"
if [ -f "$WAYLE_CFG" ]; then
    awk -v d="$DOTFILES_DIR" '{ gsub(/\/home\/[^\/"]+\/dotfiles/, d); print }' "$WAYLE_CFG" > "$WAYLE_CFG.tmp" \
        && mv -f "$WAYLE_CFG.tmp" "$WAYLE_CFG"
    # Evita monitor fixo da máquina do mantenedor (deixa o Wayle usar o monitor ativo)
    if [ "$INSTALL_STATE" != "soberano_installed" ]; then
        sed -i 's|^theming-monitor = "DP-2"$|theming-monitor = ""|' "$WAYLE_CFG" 2>/dev/null || true
    fi
    CUR_WALL=$(sed -n 's/^wallpaper = "\(.*\)"$/\1/p' "$WAYLE_CFG" | head -1)
    if [ -z "$CUR_WALL" ] || [ ! -f "$CUR_WALL" ]; then
        FIRST_WALL=$(find "$DOTFILES_DIR/wallpapers" -maxdepth 1 -type f -name '*.webp' 2>/dev/null | sort | head -1)
        if [ -n "$FIRST_WALL" ]; then
            sed -i "s|^wallpaper = .*|wallpaper = \"$FIRST_WALL\"|" "$WAYLE_CFG"
        fi
    fi
fi

# 11b. Sincronizar ícones customizados e referenciados do Wayle (incl. Beastie)
if [ "$DRY_RUN" != true ] && command -v wayle >/dev/null 2>&1; then
    info "Sincronizando ícones do painel Wayle..."
    wayle icons setup >/dev/null 2>&1 || true
    [ -d "$DOTFILES_DIR/config/wayle/icons" ] && wayle icons import "$DOTFILES_DIR/config/wayle/icons" >/dev/null 2>&1 || true
    wayle icons sync >/dev/null 2>&1 || true
fi

# 11c. Gerar pacotes duais (Hyprcursor + Xcursor) dos 23 temas antes de aplicar o tema coeso
if [ "$DRY_RUN" != true ] && [ -x "$DOTFILES_DIR/scripts/soberano-cursors-gen-rs" ]; then
    info "Gerando cursores vetoriais por tema (Hyprcursor + Xcursor)..."
    "$DOTFILES_DIR/scripts/soberano-cursors-gen-rs" --all --quiet >/dev/null 2>&1 || true
fi

# 11d. Aplicar o Tema Soberano unificado selecionado (Barra + Dashboard + Wallpaper + Matugen + Cursor + Animação + Shader)
if [ "$DRY_RUN" != true ] && [ -x "$DOTFILES_DIR/scripts/soberano-theme.sh" ]; then
    info "Aplicando Tema Soberano unificado (#$CHOSEN_THEME)..."
    "$DOTFILES_DIR/scripts/soberano-theme.sh" "$CHOSEN_THEME" >/dev/null 2>&1 || true
fi

# 12. User Services
info "Configurando serviços systemd do usuário..."
systemctl --user daemon-reload >/dev/null 2>&1 || true
systemctl --user enable --now pipewire.service pipewire-pulse.service wireplumber.service >/dev/null 2>&1 || true
_audiod_preserve_optout=false
if [ "$INSTALL_STATE" = "soberano_installed" ] || [ -f "$HOME/.config/soberano/audio/disabled" ]; then
    _audiod_en="$(systemctl --user is-enabled soberano-audiod.service 2>/dev/null || true)"
    if [ -f "$HOME/.config/soberano/audio/disabled" ] \
        || [ "$_audiod_en" = "masked" ] \
        || [ "$_audiod_en" = "masked-runtime" ] \
        || { [ "$_audiod_en" = "disabled" ] && ! systemctl --user is-active --quiet soberano-audiod.service 2>/dev/null; }; then
        _audiod_preserve_optout=true
    fi
fi
if [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; then
    systemctl --user try-restart pipewire.service pipewire-pulse.service wireplumber.service >/dev/null 2>&1 || true
    systemctl --user disable --now hyprpolkitagent.service >/dev/null 2>&1 || true
    systemctl --user disable --now wayle.service >/dev/null 2>&1 || true
    systemctl --user enable --now soberano-polkit.service >/dev/null 2>&1 || true
    systemctl --user enable --now soberano-bar.service >/dev/null 2>&1 || true
    systemctl --user enable --now awww-daemon.service >/dev/null 2>&1 || true
    systemctl --user enable --now soberano-soundd.service >/dev/null 2>&1 || true
    if [ "$_audiod_preserve_optout" = false ]; then
        systemctl --user enable --now soberano-audiod.service >/dev/null 2>&1 || true
    fi
else
    # Sem sessão gráfica ativa (SSH/TTY): apenas habilita para evitar processo zumbi fora da sessão Wayland
    systemctl --user disable hyprpolkitagent.service >/dev/null 2>&1 || true
    systemctl --user disable wayle.service >/dev/null 2>&1 || true
    systemctl --user enable soberano-polkit.service >/dev/null 2>&1 || true
    systemctl --user enable soberano-bar.service >/dev/null 2>&1 || true
    systemctl --user enable awww-daemon.service >/dev/null 2>&1 || true
    systemctl --user enable soberano-soundd.service >/dev/null 2>&1 || true
    if [ "$_audiod_preserve_optout" = false ]; then
        systemctl --user enable soberano-audiod.service >/dev/null 2>&1 || true
    fi
fi
if [ "$INSTALL_AUTOUPDATE" = true ]; then
    systemctl --user enable --now soberano-autoupdate.timer >/dev/null 2>&1 || true
    success "Auto-atualizador periódico ativado (soberano-autoupdate.timer)!"
fi

# 12a. Estado das migrações versionadas (baseline em instalação nova; aplica pendentes em reinstalação)
if [ "$DRY_RUN" != true ] && [ -x "$DOTFILES_DIR/scripts/soberano-migrate.sh" ]; then
    if [ "$INSTALL_STATE" = "soberano_installed" ]; then
        DOTFILES_DIR="$DOTFILES_DIR" CONFIG_DIR="$CONFIG_DIR" bash "$DOTFILES_DIR/scripts/soberano-migrate.sh" >/dev/null 2>&1 || true
    else
        DOTFILES_DIR="$DOTFILES_DIR" CONFIG_DIR="$CONFIG_DIR" bash "$DOTFILES_DIR/scripts/soberano-migrate.sh" --mark-baseline >/dev/null 2>&1 || true
    fi
fi

# 12a-bis. Sessão Wayland dedicada Soberano Big Picture (0% desktop, entrada passiva em /usr/share/wayland-sessions/)
if [ "$DRY_RUN" != true ] \
    && [ -f "$DOTFILES_DIR/scripts/soberano-bigpicture-session" ] \
    && [ -f "$DOTFILES_DIR/config/wayland-sessions/soberano-bigpicture.desktop" ]; then
    if sudo -n true 2>/dev/null || [ "$INTERACTIVE" = true ]; then
        sudo install -Dm755 "$DOTFILES_DIR/scripts/soberano-bigpicture-session" /usr/local/bin/soberano-bigpicture-session 2>/dev/null || true
        sudo install -Dm644 "$DOTFILES_DIR/config/wayland-sessions/soberano-bigpicture.desktop" /usr/share/wayland-sessions/soberano-bigpicture.desktop 2>/dev/null || true
    fi
fi

# 12b. Soberano Greeter (greetd + motor 60 FPS WGSL nativo com fallback automático tuigreet)
if [ "$INSTALL_GREETD" = true ] && [ "$DRY_RUN" != true ]; then
    info "Configurando login gráfico Soberano Greeter (greetd + WGSL 60 FPS)..."
    _greeter_args=()
    if [ -n "$EXISTING_DM" ] && [ "$EXISTING_DM" != "greetd" ]; then
        if [ "$INTERACTIVE" = true ] && [ -t 0 ] && [ -t 1 ]; then
            _greeter_args=(--interactive-migrate)
        else
            _greeter_args=(--replace-dm --non-interactive)
        fi
    else
        _greeter_args=(--non-interactive)
    fi
    CHOSEN_THEME="$CHOSEN_THEME" bash "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" "${_greeter_args[@]}" \
        && success "Soberano Greeter (greetd + WGSL 60 FPS + fallback tuigreet) configurado para o boot!" \
        || warn "Falha parcial ao configurar Soberano Greeter."
fi

# 13. Live Session Reload
if [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
    info "Sessão do Hyprland ativa detectada! Aplicando configurações em tempo real..."
    pgrep -x awww-daemon >/dev/null 2>&1 || (awww-daemon >/dev/null 2>&1 & sleep 0.4)
    "${DOTFILES_DIR}/scripts/WallpaperSelect.sh" --restore >/dev/null 2>&1 || true
    hyprctl reload >/dev/null 2>&1 || true
    "$DOTFILES_DIR/scripts/soberano-bar-rs" reload >/dev/null 2>&1 || systemctl --user restart soberano-bar.service >/dev/null 2>&1 || true
fi

# 14. Finished Screen
if [ "$INTERACTIVE" = true ] && command -v dialog >/dev/null 2>&1; then
    dialog --colors \
        --backtitle "$BACKTITLE" \
        --title "\Zb\Z2 Instalação Concluída com Sucesso! \ZB\Zn" \
        --msgbox \
"\Zb\Z2O Ecossistema Soberano está pronto para uso!\ZB\Zn

\ZbPrincipais Atalhos (31 Binários Nativos em Rust):\Zn
 • \ZbSuper + Enter / E:\Zn  Terminal Kitty / Soberano Files (Arquivos & .svault)
 • \ZbSuper + D / V / C:\Zn  Launcher (20 layouts) / Clipboard Visual / Calculadora
 • \ZbPrint / Super + P:\Zn  Captura + Editor Vetorial / Conta-Gotas 11x11
 • \ZbSuper + Ctrl + B:\Zn   Studio (49 Temas · 26 Barras · Menu · Bloqueio · Loja)
 • \ZbSuper + Shift + B:\Zn  Soberano Big Picture (Console Steam · Tab/Clique no Login)
 • \ZbSuper + W / M:\Zn      Galeria Wallpapers + Oficina Steam / Monitores & Hz
 • \ZbSuper + A / Alt+Tab:\Zn Overview de Workspaces / Switcher Ao Vivo
 • \ZbSuper + L / X:\Zn      Bloqueio 60 FPS WGSL / Sessão & Hibernação S4
 • \ZbSuper + Alt + O / U:\Zn Gestor Áudio PipeWire / Central Updates & Autônomo
 • \ZbSuper + G / K:\Zn      GameMode / Guia Completo de Atalhos
 • \Zbsoberano-doctor:\Zn    Auditoria forense e auto-cura (--fix --report)

$(if [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then echo "Sua sessão atual foi 100% atualizada sem reiniciar!"; elif [ "$INSTALL_GREETD" = true ]; then echo "Login gráfico \ZbSoberano Greeter (60 FPS WGSL)\Zn ativo no boot! Reinicie ou digite \Zb\Z2start-hyprland\ZB\Zn agora."; else echo "Para iniciar seu desktop agora mesmo, digite:\n   \Zb\Z2start-hyprland\ZB\Zn"; fi)" \
        22 78
    dialog --clear
    clear
else
    printf "\n"
    success "================================================================"
    success "   INSTALAÇÃO CONCLUÍDA COM SUCESSO!"
    success "================================================================"
    if [ -z "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
        if [ "$INSTALL_GREETD" = true ]; then
            printf "${C_BOLD}Login gráfico (Soberano Greeter 60 FPS WGSL + fallback tuigreet) habilitado no boot.${C_RESET}\n"
            printf "${C_BOLD}Para entrar imediatamente nesta sessão sem reiniciar:${C_RESET}\n"
        else
            printf "${C_BOLD}Para iniciar sua interface gráfica completa agora mesmo:${C_RESET}\n"
        fi
        printf "   ${C_GREEN}%s${C_RESET}\n\n" "$(command -v start-hyprland >/dev/null 2>&1 && echo "start-hyprland" || echo "Hyprland")"
    else
        printf "${C_BOLD}Todas as configurações e o Wayle foram atualizados ao vivo!${C_RESET}\n"
    fi
fi
