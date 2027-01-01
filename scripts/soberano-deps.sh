#!/usr/bin/env bash
# ==============================================================================
# Soberano — Reconciliação de dependências do projeto no update/instalação
# - Lista canônica em scripts/soberano-deps-list.sh (a mesma do install.sh)
# - Respeita provide/conflict: rustup, nvidia-580xx, jack2 etc. nunca são
#   trocados pelo pacote conflitante da série errada
# - Uso: soberano-deps.sh [--check | --list | --ensure] [--dry-run] [--quiet]
# ==============================================================================
set -uo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_PATH")" && pwd)"

# shellcheck source=scripts/soberano-deps-list.sh
source "$SCRIPT_DIR/soberano-deps-list.sh"

MODE="check"
DRY_RUN=false
QUIET=false
for arg in "$@"; do
    case "$arg" in
        --check)   MODE="check" ;;
        --list)    MODE="list" ;;
        --ensure)  MODE="ensure" ;;
        --dry-run|-n) DRY_RUN=true ;;
        --quiet|-q)   QUIET=true ;;
        -h|--help)
            cat <<'EOF'
Uso: soberano-deps.sh [opções]
  --check          Lista os pacotes ausentes (um por linha); rc=1 se houver pendências
  --list           Lista todos os pacotes exigidos para este perfil/hardware
  --ensure         Instala os pacotes ausentes via pacman (e matugen via repo/AUR)
  --dry-run        Não altera o sistema; mostra o que seria feito
  --quiet          Silencia mensagens informativas
EOF
            exit 0
            ;;
    esac
done

log_info() { [ "$QUIET" = true ] || printf ':: %s\n' "$*"; }
log_warn() { printf '⚠ %s\n' "$*" >&2; }
log_err()  { printf '✗ %s\n' "$*" >&2; }

CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
PROFILE="full"
BUILD_MODE="binary"
if [ -f "$CONFIG_DIR/soberano/system.conf" ]; then
    _profile="$(grep -m1 '^INSTALL_PROFILE=' "$CONFIG_DIR/soberano/system.conf" 2>/dev/null | cut -d= -f2 | tr -d '"' || true)"
    _build="$(grep -m1 '^BUILD_MODE=' "$CONFIG_DIR/soberano/system.conf" 2>/dev/null | cut -d= -f2 | tr -d '"' || true)"
    [ "$_profile" = "minimal" ] || [ "$_profile" = "full" ] && PROFILE="$_profile"
    case "$_build" in
        source|partial|binary) BUILD_MODE="$_build" ;;
    esac
fi

# Símbolo satisfeito por pacote instalado OU por provide (ex.: nvidia-580xx-utils
# fornece nvidia-utils; rustup fornece rust; jack2 fornece jack).
pkg_satisfied() {
    local pkg="$1"
    pacman -Qq "$pkg" >/dev/null 2>&1 && return 0
    pacman -T "$pkg" >/dev/null 2>&1 && return 0
    return 1
}

has_nvidia_kernel_driver() {
    pacman -T NVIDIA-MODULE >/dev/null 2>&1 && return 0
    local pkg
    for pkg in nvidia nvidia-dkms nvidia-open nvidia-open-dkms \
        linux-cachyos-nvidia-open linux-cachyos-nvidia \
        linux-cachyos-eac-nvidia-open linux-cachyos-eac-nvidia \
        nvidia-580xx-dkms nvidia-580xx-open-dkms; do
        pacman -Qq "$pkg" >/dev/null 2>&1 && return 0
    done
    return 1
}

pick_nvidia_driver_pkg() {
    local pkg
    for pkg in nvidia-open-dkms nvidia-open nvidia-dkms; do
        if pacman -Si "$pkg" >/dev/null 2>&1; then
            printf '%s\n' "$pkg"
            return 0
        fi
    done
    return 1
}

REQUIRED=()
REQUIRED+=("${SOBERANO_BASE_PKGS[@]}")
if [ "$PROFILE" = "minimal" ]; then
    REQUIRED+=("${SOBERANO_STACK_MINIMAL[@]}")
else
    REQUIRED+=("${SOBERANO_STACK_FULL[@]}")
fi
REQUIRED+=("${SOBERANO_FILES_RUNTIME_PKGS[@]}")

# JACK: só pede pipewire-jack se não houver provedor jack (ex.: jack2 no CachyOS)
if [ "$PROFILE" != "minimal" ] && ! pacman -T jack >/dev/null 2>&1; then
    REQUIRED+=(pipewire-jack)
fi

# Toolchain Rust: respeita rustup (provide de rust)
if ! pkg_satisfied rust; then
    REQUIRED+=(rust)
fi

# Dependências de compilação para perfis que recompilam a suíte nativa
if [ "$BUILD_MODE" = "source" ]; then
    REQUIRED+=(devtools)
fi
if [ "$BUILD_MODE" = "source" ] || [ "$BUILD_MODE" = "partial" ]; then
    REQUIRED+=(pkgconf clang libpipewire)
fi

# GPU: mesma detecção do install.sh, mas provider-aware (não reinstala a série 620
# quando nvidia-580xx-utils já fornece nvidia-utils/lib32-nvidia-utils)
HAS_MULTILIB=false
pacman -Sl multilib >/dev/null 2>&1 && HAS_MULTILIB=true

HAS_NVIDIA=false
HAS_AMD_GPU=false
HAS_INTEL_GPU=false
IS_VM=false
if command -v lspci >/dev/null 2>&1; then
    PCI_DISPLAYS="$(lspci 2>/dev/null | grep -iE '(vga|3d|display)' || true)"
    printf '%s\n' "$PCI_DISPLAYS" | grep -qi '\bnvidia\b' && HAS_NVIDIA=true
    printf '%s\n' "$PCI_DISPLAYS" | grep -qiE '\b(amd|radeon|amdgpu)\b|advanced micro devices' && HAS_AMD_GPU=true
    printf '%s\n' "$PCI_DISPLAYS" | grep -qi '\bintel\b' && HAS_INTEL_GPU=true
    printf '%s\n' "$PCI_DISPLAYS" | grep -qiE '(vmware|virtualbox|qemu|virtio|bochs)' && IS_VM=true
fi

if [ "$IS_VM" = true ]; then
    REQUIRED+=(mesa xf86-video-vmware)
fi
if [ "$HAS_NVIDIA" = true ]; then
    REQUIRED+=(egl-wayland)
    if ! pkg_satisfied nvidia-utils; then
        REQUIRED+=(nvidia-utils)
    fi
    if [ "$HAS_MULTILIB" = true ] && ! pkg_satisfied lib32-nvidia-utils; then
        REQUIRED+=(lib32-nvidia-utils)
    fi
    if ! has_nvidia_kernel_driver; then
        NV_DRV="$(pick_nvidia_driver_pkg || true)"
        [ -n "$NV_DRV" ] && REQUIRED+=("$NV_DRV")
    fi
fi
if [ "$HAS_AMD_GPU" = true ]; then
    REQUIRED+=(mesa vulkan-radeon)
    if [ "$HAS_MULTILIB" = true ]; then
        REQUIRED+=(lib32-mesa lib32-vulkan-radeon)
    fi
fi
if [ "$HAS_INTEL_GPU" = true ]; then
    REQUIRED+=(mesa vulkan-intel intel-media-driver libva-intel-driver)
fi

# Resolve a lista final em lote: um único `pacman -T` já considera provides
# (nvidia-580xx-utils -> nvidia-utils, rustup -> rust, jack2 -> jack) e um único
# `pacman -Slq` mapeia disponibilidade nos repositórios (rápido o bastante para
# rodar em todo update sem custo perceptível).
ALL=()
declare -A _seen=()
for pkg in "${REQUIRED[@]}"; do
    [ -n "$pkg" ] || continue
    [ -n "${_seen[$pkg]:-}" ] && continue
    _seen[$pkg]=1
    ALL+=("$pkg")
done

declare -A _unsat=()
if [ ${#ALL[@]} -gt 0 ]; then
    while IFS= read -r line; do
        [ -n "$line" ] && _unsat["$line"]=1
    done < <(pacman -T "${ALL[@]}" 2>/dev/null || true)
fi

declare -A _avail=()
while IFS= read -r line; do
    [ -n "$line" ] && _avail["$line"]=1
done < <(pacman -Slq 2>/dev/null || true)

MISSING=()
UNAVAILABLE=()
for pkg in "${ALL[@]}"; do
    [ -n "${_unsat[$pkg]:-}" ] || continue
    if [ -n "${_avail[$pkg]:-}" ]; then
        MISSING+=("$pkg")
    else
        UNAVAILABLE+=("$pkg")
    fi
done

# AUR essencial: matugen (gerador de paletas Matugen)
MATUGEN_MISSING=false
if ! command -v matugen >/dev/null 2>&1 && ! pkg_satisfied matugen; then
    MATUGEN_MISSING=true
fi

if [ "$MODE" = "list" ]; then
    printf '%s\n' "${REQUIRED[@]}" | awk '!seen[$0]++'
    exit 0
fi

if [ "$MODE" = "check" ]; then
    if [ ${#MISSING[@]} -gt 0 ]; then
        printf '%s\n' "${MISSING[@]}"
    fi
    [ "$MATUGEN_MISSING" = true ] && printf 'matugen\n'
    if [ ${#MISSING[@]} -gt 0 ] || [ "$MATUGEN_MISSING" = true ]; then
        exit 1
    fi
    exit 0
fi

# --ensure: instala o que falta
if [ ${#UNAVAILABLE[@]} -gt 0 ]; then
    log_warn "Pacotes indisponíveis nos repositórios (ignorados): ${UNAVAILABLE[*]}"
fi

if [ ${#MISSING[@]} -eq 0 ] && [ "$MATUGEN_MISSING" = false ]; then
    log_info "Dependências do Soberano já estão completas."
    exit 0
fi

if [ "$DRY_RUN" = true ]; then
    if [ ${#MISSING[@]} -gt 0 ]; then
        log_info "[DRY-RUN] Instalaria via pacman: ${MISSING[*]}"
    fi
    if [ "$MATUGEN_MISSING" = true ]; then
        log_info "[DRY-RUN] Instalaria matugen (repositório ou AUR matugen-bin)"
    fi
    exit 0
fi

run_root() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    else
        sudo "$@"
    fi
}

if [ ! -e /var/lib/pacman/db.lck ]; then
    # Migrações de áudio legado (mesma regra do install.sh) apenas quando o
    # pacote conflitante está instalado e o sucessor será instalado agora.
    if pacman -Qq pulseaudio >/dev/null 2>&1; then
        case " ${MISSING[*]} " in
            *" pipewire-pulse "*)
                log_warn "pulseaudio legado detectado — migrando para pipewire-pulse sem conflito..."
                run_root pacman -Rdd --noconfirm pulseaudio pulseaudio-alsa pulseaudio-bluetooth pulseaudio-jack >/dev/null 2>&1 || true
                ;;
        esac
    fi
    if pacman -Qq pipewire-media-session >/dev/null 2>&1; then
        case " ${MISSING[*]} " in
            *" wireplumber "*)
                log_warn "pipewire-media-session legado detectado — migrando para wireplumber..."
                run_root pacman -Rdd --noconfirm pipewire-media-session >/dev/null 2>&1 || true
                ;;
        esac
    fi
else
    log_err "pacman está ocupado (/var/lib/pacman/db.lck) — dependências serão verificadas na próxima execução."
    exit 3
fi

if [ ${#MISSING[@]} -gt 0 ]; then
    log_info "Instalando dependências ausentes do Soberano (${#MISSING[@]}): ${MISSING[*]}"
    if ! run_root pacman -S --needed --noconfirm "${MISSING[@]}"; then
        log_err "pacman -S falhou ao instalar dependências do Soberano."
        exit 1
    fi
fi

if [ "$MATUGEN_MISSING" = true ]; then
    if pacman -Si matugen >/dev/null 2>&1; then
        log_info "Instalando matugen (repositório oficial)..."
        run_root pacman -S --needed --noconfirm matugen || { log_err "Falha ao instalar matugen."; exit 1; }
    else
        AUR_CMD=""
        command -v yay >/dev/null 2>&1 && AUR_CMD="yay"
        [ -z "$AUR_CMD" ] && command -v paru >/dev/null 2>&1 && AUR_CMD="paru"
        if [ -n "$AUR_CMD" ]; then
            log_info "Instalando matugen-bin via AUR ($AUR_CMD)..."
            "$AUR_CMD" -S --needed --noconfirm matugen-bin || { log_err "Falha ao instalar matugen-bin via AUR."; exit 1; }
        else
            log_warn "matugen ausente e nenhum helper AUR (yay/paru) disponível — instale matugen-bin manualmente."
            exit 1
        fi
    fi
fi

# Confere o resultado real (sem confiar apenas no código de saída do pacman)
if [ ${#MISSING[@]} -gt 0 ]; then
    STILL="$(pacman -T "${MISSING[@]}" 2>/dev/null || true)"
    if [ -n "$STILL" ]; then
        log_err "Pacotes ainda ausentes após instalação: $(printf '%s' "$STILL" | paste -sd' ' -)"
        exit 1
    fi
fi
if [ "$MATUGEN_MISSING" = true ] && ! command -v matugen >/dev/null 2>&1 && ! pkg_satisfied matugen; then
    log_err "matugen ainda ausente após instalação."
    exit 1
fi

log_info "Dependências do Soberano sincronizadas."
exit 0
