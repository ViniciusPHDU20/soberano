#!/usr/bin/env bash
# ==============================================================================
# Soberano System Updater & Multi-CPU Native Source Compiler
# Supports choosing per-update between:
#   - fast   : binary pacman -Syu + AUR + dotfiles
#   - aur    : pacman -Syu + rebuild AUR packages & native Rust suite for host CPU
#   - source : Gentoo-style makepkg native source compilation via pkgctl/ABS + AUR + Rust
# ==============================================================================
set -euo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_PATH")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/soberano"
NATIVE_STAMP="$STATE_DIR/native-build.stamp"
SYS_CONF="${CONFIG_DIR}/soberano/system.conf"

C_RESET="\033[0m"
C_BOLD="\033[1m"
C_BLUE="\033[1;34m"
C_GREEN="\033[1;32m"
C_YELLOW="\033[1;33m"
C_RED="\033[1;31m"

info()    { printf "${C_BLUE}::${C_RESET} ${C_BOLD}%s${C_RESET}\n" "$*"; }
success() { printf "${C_GREEN}✓${C_RESET} ${C_BOLD}%s${C_RESET}\n" "$*"; }
warn()    { printf "${C_YELLOW}⚠${C_RESET} %s\n" "$*"; }

# Load CPU/Multi-arch/Anti-OOM helper
if [ -f "$DOTFILES_DIR/scripts/soberano-cpu-env.sh" ]; then
    # shellcheck disable=SC1091
    source "$DOTFILES_DIR/scripts/soberano-cpu-env.sh"
    soberano_detect_env
else
    HOST_ARCH="$(uname -m)"
    CPU_ARCH="native"
    CPU_CORES="$(nproc 2>/dev/null || echo 4)"
    SAFE_JOBS="$CPU_CORES"
    OPTIMIZED_CFLAGS="-march=native -O3"
    OPTIMIZED_RUSTFLAGS="-C target-cpu=native"
fi

# Defaults (may be overridden by system.conf or CLI)
INSTALL_PROFILE="full"
BUILD_MODE="binary"
SYSUP_DEFAULT_MODE="fast"
SYSUP_REBUILD_SCOPE="desktop"
AUTO_UPDATE_MODE="periodic"
AUTO_UPDATE_TIME="04:00"
AUTO_UPDATE_NOTIFY_SYS="true"
if [ -f "$SYS_CONF" ]; then
    # shellcheck disable=SC1090
    source "$SYS_CONF" 2>/dev/null || true
fi

MODE="$SYSUP_DEFAULT_MODE"
SCOPE="$SYSUP_REBUILD_SCOPE"
DRY_RUN=false
SAVE_DEFAULT=false
PROJECT_ONLY=false
FORCE_REBUILD=false
BOOTSTRAP_PROFILE=""

while [ $# -gt 0 ]; do
    case "$1" in
        -h|--help)
            cat <<EOF
soberano-sysup-run — Atualizador Soberano com compilação nativa opcional
Uso:
  soberano-sysup-run.sh [--mode fast|aur|source] [--scope desktop|all] [--project-only] [--force-rebuild] [--save-default] [--dry-run]
  soberano-sysup-run.sh --bootstrap-source [minimal|full]
EOF
            exit 0
            ;;
        --mode)
            shift; MODE="${1:-fast}" ;;
        --mode=*)
            MODE="${1#--mode=}" ;;
        --scope)
            shift; SCOPE="${1:-desktop}" ;;
        --scope=*)
            SCOPE="${1#--scope=}" ;;
        --project-only)
            PROJECT_ONLY=true ;;
        --force-rebuild|--force)
            FORCE_REBUILD=true ;;
        --save-default)
            SAVE_DEFAULT=true ;;
        --dry-run)
            DRY_RUN=true ;;
        --bootstrap-source)
            shift; BOOTSTRAP_PROFILE="${1:-full}" ;;
    esac
    shift
done

DESKTOP_SOURCE_CORE=(
    awww
    matugen
    kitty
    hyprland
    btop
    fastfetch
)

NONINTERACTIVE_GIT_ENV=(
    GIT_TERMINAL_PROMPT=0
    GIT_ASKPASS=/bin/true
    GIT_CONFIG_COUNT=1
    GIT_CONFIG_KEY_0=credential.helper
    GIT_CONFIG_VALUE_0=
)

detect_aur_helper() {
    if command -v yay >/dev/null 2>&1; then
        echo "yay"
    elif command -v paru >/dev/null 2>&1; then
        echo "paru"
    else
        echo ""
    fi
}

# Query pacman sync DB via expac when available: prints "repo|pkgbase" for Arch official repos,
# or "NON_ARCH|<first_repo>" if the package only exists in distro/third-party repos (cachyos, chaotic-aur, etc.).
resolve_arch_origin() {
    local pkg="$1"
    if command -v expac >/dev/null 2>&1; then
        local lines arch_base="" first_repo=""
        lines=$(LC_ALL=C expac -S '%r|%e' "$pkg" 2>/dev/null || true)
        if [ -n "$lines" ]; then
            while IFS='|' read -r repo base; do
                [ -z "$first_repo" ] && first_repo="$repo"
                case "$repo" in
                    core|extra|multilib|core-testing|extra-testing|multilib-testing)
                        if [ -z "$base" ] || [ "$base" = "(null)" ]; then
                            base="$pkg"
                        fi
                        arch_base="$base"
                        break
                        ;;
                esac
            done <<< "$lines"
            if [ -n "$arch_base" ]; then
                printf 'ARCH|%s\n' "$arch_base"
                return 0
            elif [ -n "$first_repo" ]; then
                printf 'NON_ARCH|%s\n' "$first_repo"
                return 0
            fi
        fi
    fi
    printf 'ARCH|%s\n' "$(resolve_pkgbase "$pkg")"
}

resolve_pkgbase() {
    if command -v expac >/dev/null 2>&1; then
        local expac_base
        expac_base=$(LC_ALL=C expac -S '%e' "$1" 2>/dev/null | head -n1 || true)
        if [ -n "$expac_base" ] && [ "$expac_base" != "(null)" ]; then
            echo "$expac_base"
            return 0
        fi
    fi
    case "$1" in
        pipewire|pipewire-*|libpipewire|gst-plugin-pipewire|alsa-card-profiles) echo "pipewire" ;;
        kitty|kitty-*)                   echo "kitty" ;;
        wireplumber|libwireplumber)      echo "wireplumber" ;;
        *)                               echo "$1" ;;
    esac
}

is_heavy_source_excluded() {
    local name="$1"
    case "$name" in
        *-bin|gcc|gcc-*|libgcc|libstdc++|libasan|libhwasan|liblsan|libtsan|libubsan|libatomic|libgfortran|libgomp|libobjc|libquadmath|lib32-gcc-libs|llvm|llvm-*|clang|lld|lldb|rust|rust-src|rustc-*|cef|chromium|firefox|thunderbird|qt6-webengine|webkit*|libreoffice*|wine|wine-*|proton*|electron*|linux|linux-*)
            return 0 ;;
    esac
    return 1
}

is_in_desktop_scope() {
    local pkg="$1"
    for p in "${DESKTOP_SOURCE_CORE[@]}"; do
        [ "$pkg" = "$p" ] && return 0
    done
    case "$pkg" in
        hypr*|aquamarine|xdg-desktop-portal-hyprland|mesa|pipewire*|wireplumber*|kitty*|gst-plugin-pipewire|alsa-card-profiles|libpipewire)
            return 0 ;;
    esac
    return 1
}

build_official_pkg_from_source() {
    local pkg="$1"
    if is_heavy_source_excluded "$pkg"; then
        info "Pulando compilação de '$pkg' (pré-compilado ou toolchain/browser pesado); mantendo binário pacman."
        return 1
    fi

    local origin_kind origin_val
    IFS='|' read -r origin_kind origin_val < <(resolve_arch_origin "$pkg")
    if [ "$origin_kind" = "NON_ARCH" ]; then
        warn "Pacote '$pkg' pertence ao repo '$origin_val' (sem PKGBUILD no GitLab oficial Arch); mantendo binário do repositório."
        return 1
    fi
    local pkgbase="${origin_val:-$pkg}"
    if is_heavy_source_excluded "$pkgbase"; then
        info "Pulando compilação de '$pkg' (base '$pkgbase' pesada/excluída); mantendo binário pacman."
        return 1
    fi

    local build_root="${XDG_CACHE_HOME:-$HOME/.cache}/soberano/src-build"
    mkdir -p "$build_root"
    local pkg_dir="$build_root/$pkgbase"
    rm -rf "$pkg_dir"

    info "Baixando PKGBUILD oficial de '$pkgbase' (anônimo, sem login)..."
    local cloned=false
    if command -v pkgctl >/dev/null 2>&1; then
        if (cd "$build_root" && env "${NONINTERACTIVE_GIT_ENV[@]}" pkgctl repo clone --protocol=https "$pkgbase" </dev/null >/dev/null 2>&1); then
            cloned=true
        fi
    fi
    if [ "$cloned" = false ]; then
        local git_pkg="${pkgbase//+/%2B}"
        if env "${NONINTERACTIVE_GIT_ENV[@]}" git -c credential.helper= clone --depth 1 "https://gitlab.archlinux.org/archlinux/packaging/packages/${git_pkg}.git" "$pkg_dir" </dev/null >/dev/null 2>&1; then
            cloned=true
        fi
    fi

    if [ "$cloned" = false ] || [ ! -f "$pkg_dir/PKGBUILD" ]; then
        rm -rf "$pkg_dir"
        warn "PKGBUILD oficial indisponível para '$pkgbase'; mantendo pacote do repositório."
        return 1
    fi

    # Align pkgrel with distro repo rebuild suffix (e.g. CachyOS 2.1 vs Arch 2) when pkgver matches,
    # and skip source build when upstream pkgver differs (e.g. Manjaro/delayed repos) to preserve ABI.
    local repo_ver repo_no_epoch repo_pkgver repo_pkgrel pb_pkgver pb_pkgrel
    repo_ver=$(LC_ALL=C pacman -Si "$pkg" 2>/dev/null | awk -F': ' '/^Version/{print $2; exit}' || true)
    if [ -n "$repo_ver" ]; then
        repo_no_epoch="${repo_ver#*:}"
        repo_pkgver="${repo_no_epoch%-*}"
        repo_pkgrel="${repo_no_epoch##*-}"
        IFS='|' read -r pb_pkgver pb_pkgrel < <(bash -c 'source "$1" >/dev/null 2>&1 && printf "%s|%s\n" "${pkgver:-}" "${pkgrel:-}"' _ "$pkg_dir/PKGBUILD" 2>/dev/null || true)
        if [ -n "$pb_pkgver" ] && [ -n "$repo_pkgver" ] && [ "$pb_pkgver" != "$repo_pkgver" ]; then
            warn "Versão do PKGBUILD Arch ($pb_pkgver) difere do repo $DISTRO_NAME ($repo_pkgver) para '$pkgbase'; mantendo binário do repositório para preservar ABI."
            rm -rf "$pkg_dir"
            return 1
        fi
        if [ -n "$pb_pkgver" ] && [ -n "$pb_pkgrel" ] && [ "$pb_pkgver" = "$repo_pkgver" ] && [ "$pb_pkgrel" != "$repo_pkgrel" ]; then
            if command -v vercmp >/dev/null 2>&1 && [ "$(vercmp "$repo_pkgrel" "$pb_pkgrel" 2>/dev/null || echo 0)" -gt 0 ]; then
                sed -i -E "s|^pkgrel=.*|pkgrel=${repo_pkgrel}|" "$pkg_dir/PKGBUILD"
                info "Alinhando pkgrel de '$pkgbase' ($pb_pkgrel -> $repo_pkgrel) para compatibilidade com $DISTRO_NAME."
            fi
        fi
    fi

    info "Compilando '$pkgbase' nativamente para $CPU_ARCH (-j$SAFE_JOBS)..."
    if (cd "$pkg_dir" && env "${NONINTERACTIVE_GIT_ENV[@]}" CFLAGS="$OPTIMIZED_CFLAGS" CXXFLAGS="$OPTIMIZED_CXXFLAGS" MAKEFLAGS="-j$SAFE_JOBS" RUSTFLAGS="$OPTIMIZED_RUSTFLAGS" makepkg -srf --nocheck --noconfirm); then
        local pkg_files=() to_install=() f subname
        shopt -s nullglob
        pkg_files=("$pkg_dir"/*.pkg.tar.*)
        shopt -u nullglob
        for f in "${pkg_files[@]}"; do
            case "$f" in *.sig) continue ;; esac
            subname=$(pacman -Qqp "$f" 2>/dev/null || true)
            [ -n "$subname" ] || continue
            if [ "$subname" = "$pkg" ] || pacman -Qq "$subname" >/dev/null 2>&1; then
                to_install+=("$f")
            fi
        done
        if [ ${#to_install[@]} -gt 0 ] && sudo pacman -U --noconfirm "${to_install[@]}"; then
            rm -rf "$pkg_dir"
            success "'$pkgbase' compilado e instalado nativamente (${#to_install[@]} pacote(s))!"
            return 0
        fi
    fi

    warn "Compilação de '$pkgbase' falhou; usando pacote oficial como fallback seguro."
    rm -rf "$pkg_dir"
    return 1
}

if [ -n "$BOOTSTRAP_PROFILE" ]; then
    if [ "$DRY_RUN" = true ]; then
        info "[DRY-RUN] Bootstrap source ($BOOTSTRAP_PROFILE): ${DESKTOP_SOURCE_CORE[*]}"
        exit 0
    fi
    for p in awww matugen hyprland; do
        if [ "$BOOTSTRAP_PROFILE" = "minimal" ] && { [ "$p" = "btop" ] || [ "$p" = "fastfetch" ]; }; then
            continue
        fi
        build_official_pkg_from_source "$p" || sudo pacman -S --needed --noconfirm "$p" || true
    done
    exit 0
fi

save_system_conf() {
    case "$MODE" in
        source) BUILD_MODE="source" ;;
        aur)    BUILD_MODE="partial" ;;
        *)      BUILD_MODE="binary" ;;
    esac
    mkdir -p "$(dirname "$SYS_CONF")"
    cat > "$SYS_CONF" << EOF
# Soberano System Profile & Build Configuration
INSTALL_PROFILE="$INSTALL_PROFILE"
BUILD_MODE="$BUILD_MODE"
SYSUP_DEFAULT_MODE="$MODE"
SYSUP_REBUILD_SCOPE="$SCOPE"
AUTO_UPDATE_MODE="$AUTO_UPDATE_MODE"
AUTO_UPDATE_TIME="$AUTO_UPDATE_TIME"
AUTO_UPDATE_NOTIFY_SYS="$AUTO_UPDATE_NOTIFY_SYS"
CPU_ARCH="$CPU_ARCH"
HOST_ARCH="$HOST_ARCH"
SAFE_JOBS="$SAFE_JOBS"
EOF
    success "Preferência salva em $SYS_CONF (padrão: $MODE / build=$BUILD_MODE / escopo=$SCOPE)"
}

if [ "$SAVE_DEFAULT" = true ] && [ "$DRY_RUN" != true ]; then
    save_system_conf
fi

# Returns 0 if the local native-build.stamp already matches this CPU, rustc, and commit
# (either current HEAD or pre-pull OLD_HEAD when soberano-update already rebuilt changed crates).
# Sets NATIVE_STAMP_REASON with a human-readable explanation.
NATIVE_STAMP_REASON=""
native_suite_is_current() {
    local old_head="${1:-}"
    local cur_head cur_rustc st_commit st_cpu st_rustc
    cur_head="$(git -C "$DOTFILES_DIR" rev-parse HEAD 2>/dev/null || echo unknown)"
    cur_rustc="$(rustc --version 2>/dev/null || echo unknown)"

    if [ "$FORCE_REBUILD" = true ]; then
        NATIVE_STAMP_REASON="recompilação forçada (--force-rebuild)"
        return 1
    fi
    if [ ! -f "$NATIVE_STAMP" ]; then
        NATIVE_STAMP_REASON="primeira compilação nativa para $CPU_ARCH"
        return 1
    fi
    st_commit="$(grep -m1 '^COMMIT=' "$NATIVE_STAMP" 2>/dev/null | cut -d= -f2- || true)"
    st_cpu="$(grep -m1 '^CPU_ARCH=' "$NATIVE_STAMP" 2>/dev/null | cut -d= -f2- || true)"
    st_rustc="$(grep -m1 '^RUSTC=' "$NATIVE_STAMP" 2>/dev/null | cut -d= -f2- || true)"

    if [ "$st_cpu" != "$CPU_ARCH" ]; then
        NATIVE_STAMP_REASON="CPU alterada (${st_cpu:-desconhecida} -> $CPU_ARCH)"
        return 1
    fi
    if [ "$st_rustc" != "$cur_rustc" ]; then
        NATIVE_STAMP_REASON="toolchain Rust atualizada (${st_rustc:-desconhecida} -> $cur_rustc)"
        return 1
    fi
    if [ "$st_commit" = "$cur_head" ] || { [ -n "$old_head" ] && [ "$st_commit" = "$old_head" ]; }; then
        NATIVE_STAMP_REASON="já compilada nativamente para $CPU_ARCH (commit ${cur_head:0:7})"
        return 0
    fi
    NATIVE_STAMP_REASON="commit divergiu do último build nativo (${st_commit:0:7} -> ${cur_head:0:7})"
    return 1
}

write_native_stamp() {
    local cur_head cur_rustc
    cur_head="$(git -C "$DOTFILES_DIR" rev-parse HEAD 2>/dev/null || echo unknown)"
    cur_rustc="$(rustc --version 2>/dev/null || echo unknown)"
    mkdir -p "$STATE_DIR" 2>/dev/null || true
    printf 'COMMIT=%s\nCPU_ARCH=%s\nRUSTC=%s\n' "$cur_head" "$CPU_ARCH" "$cur_rustc" > "$NATIVE_STAMP" 2>/dev/null || true
}

# Ensures the 24-binary Rust suite is natively compiled for this CPU without wasting time
# rebuilding unchanged crates when clicking "Atualizar tudo" again.
sync_native_rust_suite() {
    local old_head="${1:-}"
    local extra_flag="${2:-}"
    [ -f "$DOTFILES_DIR/tools/build.sh" ] || return 0

    local build_args=()
    [ -n "$extra_flag" ] && build_args+=("$extra_flag")

    if native_suite_is_current "$old_head"; then
        info "Verificando suíte Rust ($NATIVE_STAMP_REASON)..."
        if bash "$DOTFILES_DIR/tools/build.sh" --if-stale --clean "${build_args[@]}"; then
            write_native_stamp
        fi
    else
        info "Compilando toda a suíte Rust nativamente para $CPU_ARCH ($NATIVE_STAMP_REASON)..."
        bash "$DOTFILES_DIR/tools/build.sh" --force --clean "${build_args[@]}" || true
    fi
}

# Project-only mode: updates Soberano dotfiles + Rust tools without touching pacman/sudo
if [ "$PROJECT_ONLY" = true ]; then
    info "Soberano Update (Somente Projeto) — Modo: ${MODE^^} | CPU: ${CPU_ARCH} (-j${SAFE_JOBS})"
    if [ "$DRY_RUN" = true ]; then
        _dry_rust=" (modo pré-compilado)"
        if [ "$MODE" != "fast" ]; then
            if native_suite_is_current ""; then
                _dry_rust=" + verificação rápida --if-stale ($NATIVE_STAMP_REASON)"
            else
                _dry_rust=" + tools/build.sh --force --clean ($NATIVE_STAMP_REASON)"
            fi
        fi
        printf " • Ação: soberano-update.sh (git pull + migrações + unidades)%s\n" "$_dry_rust"
        exit 0
    fi
    _pre_head="$(git -C "$DOTFILES_DIR" rev-parse HEAD 2>/dev/null || echo "")"
    info "[1/2] Sincronizando repositório Soberano e migrações..."
    SOBERANO_PROJECT_ONLY=1 SOBERANO_SKIP_LEGACY_PROMPT=1 SOBERANO_BUILD_MODE_OVERRIDE="$MODE" \
        bash "$DOTFILES_DIR/scripts/soberano-update.sh" || true
    if [ "$MODE" != "fast" ] && [ -f "$DOTFILES_DIR/tools/build.sh" ]; then
        info "[2/2] Validando suíte Rust nativa para $CPU_ARCH..."
        sync_native_rust_suite "$_pre_head" "--no-sudo"
    else
        info "[2/2] Binários portáteis verificados (modo pré-compilado)."
    fi
    if [ -x "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" ]; then
        _proj_legacy="$(bash "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" --list 2>/dev/null | paste -sd, - || true)"
        if [ -n "$_proj_legacy" ]; then
            info "Pacotes legados elegíveis para remoção segura: ${_proj_legacy} (rode soberano-cleanup-legacy ou atualize com pacman)."
        fi
    fi
    success "Projeto Soberano atualizado com sucesso!"
    exit 0
fi

AUR_CMD=$(detect_aur_helper)

info "Soberano SysUp — Modo: ${MODE^^} | Escopo: ${SCOPE} | CPU: ${CPU_ARCH} (-j${SAFE_JOBS}) | Distro: ${DISTRO_NAME}"

# Gather pending repo updates safely
PENDING_REPO=()
if command -v checkupdates >/dev/null 2>&1; then
    mapfile -t PENDING_REPO < <(checkupdates 2>/dev/null | awk '{print $1}' || true)
elif command -v pacman >/dev/null 2>&1; then
    mapfile -t PENDING_REPO < <(pacman -Quq 2>/dev/null || true)
fi

PENDING_AUR=()
if [ -n "$AUR_CMD" ]; then
    mapfile -t PENDING_AUR < <($AUR_CMD -Quaq 2>/dev/null || true)
fi

if [ "$DRY_RUN" = true ]; then
    printf " • Modo selecionado:    %s (escopo: %s)\n" "$MODE" "$SCOPE"
    printf " • Flags nativas:       %s | %s (-j%s)\n" "$OPTIMIZED_CFLAGS" "$OPTIMIZED_RUSTFLAGS" "$SAFE_JOBS"
    printf " • Updates oficiais:    %d pacote(s) [%s]\n" "${#PENDING_REPO[@]}" "${PENDING_REPO[*]:-nenhum}"
    printf " • Updates AUR:         %d pacote(s) [%s]\n" "${#PENDING_AUR[@]}" "${PENDING_AUR[*]:-nenhum}"
    if [ "$MODE" != "fast" ]; then
        if native_suite_is_current ""; then
            printf " • Suíte Rust nativa:   verificação rápida --if-stale (%s)\n" "$NATIVE_STAMP_REASON"
        else
            printf " • Suíte Rust nativa:   compilação nativa completa (%s)\n" "$NATIVE_STAMP_REASON"
        fi
    fi
    if [ "$MODE" = "source" ] && [ ${#PENDING_REPO[@]} -gt 0 ]; then
        printf " • Alvos PKGBUILD:\n"
        for pkg in "${PENDING_REPO[@]}"; do
            if [ "$SCOPE" = "all" ] || is_in_desktop_scope "$pkg"; then
                if is_heavy_source_excluded "$pkg"; then
                    printf "    - %s (binário pacman: excluído/pesado)\n" "$pkg"
                    continue
                fi
                IFS='|' read -r origin_kind origin_val < <(resolve_arch_origin "$pkg")
                if [ "$origin_kind" = "NON_ARCH" ]; then
                    printf "    - %s (binário pacman: repo %s)\n" "$pkg" "$origin_val"
                elif is_heavy_source_excluded "$origin_val"; then
                    printf "    - %s (binário pacman: base %s excluída/pesada)\n" "$pkg" "$origin_val"
                elif [ "$origin_val" != "$pkg" ]; then
                    printf "    - %s (compilar do fonte -> base: %s)\n" "$pkg" "$origin_val"
                else
                    printf "    - %s (compilar do fonte)\n" "$pkg"
                fi
            else
                printf "    - %s (binário pacman)\n" "$pkg"
            fi
        done
    fi
    exit 0
fi

# Run lightweight read-only preflight before requesting sudo or mutating packages
if [ -x "$DOTFILES_DIR/scripts/soberano-doctor.sh" ]; then
    if ! bash "$DOTFILES_DIR/scripts/soberano-doctor.sh" --preflight --quiet; then
        printf '\033[1;31m✗\033[0m Pré-voo do Soberano Doctor bloqueou o upgrade. Corrija os itens FAIL acima e tente novamente.\n' >&2
        exit 1
    fi
fi

# Use passwordless hardened root helper when autonomous mode is active and no AUR build needs sudo
USE_AUTO_HELPER_FAST=false
if [ "$MODE" = "fast" ] && [ ${#PENDING_AUR[@]} -eq 0 ] \
    && [ -x /usr/local/libexec/soberano-sysup-helper ] \
    && timeout 2 sudo -n -l /usr/local/libexec/soberano-sysup-helper --helper-pacman-syu >/dev/null 2>&1; then
    USE_AUTO_HELPER_FAST=true
else
    # Require sudo interactively
    sudo -v
fi

check_disk_space_preflight() {
    local mode="${1:-fast}"
    local min_root=2048 min_home=1024 min_boot=150
    if [ "$mode" = "source" ]; then
        min_root=4096
        min_home=3072
    fi
    local root_mb home_mb boot_mb root_dev boot_dev
    root_mb="$(LC_ALL=C df -Pm / 2>/dev/null | awk 'NR==2{print $4}' || echo "")"
    home_mb="$(LC_ALL=C df -Pm "$HOME" 2>/dev/null | awk 'NR==2{print $4}' || echo "")"
    if [ -n "$root_mb" ] && [ "$root_mb" -lt "$min_root" ] 2>/dev/null; then
        printf '\033[1;31m✗\033[0m Espaço livre insuficiente em / (%s MiB < %s MiB). Libere espaço antes de atualizar.\n' "$root_mb" "$min_root" >&2
        exit 1
    fi
    if [ -n "$home_mb" ] && [ "$home_mb" -lt "$min_home" ] 2>/dev/null; then
        printf '\033[1;31m✗\033[0m Espaço livre insuficiente em %s (%s MiB < %s MiB). Libere espaço antes de atualizar.\n' "$HOME" "$home_mb" "$min_home" >&2
        exit 1
    fi
    if [ -d /boot ]; then
        root_dev="$(LC_ALL=C df -P / 2>/dev/null | awk 'NR==2{print $1}' || echo "")"
        boot_dev="$(LC_ALL=C df -P /boot 2>/dev/null | awk 'NR==2{print $1}' || echo "")"
        if [ -n "$boot_dev" ] && [ "$boot_dev" != "$root_dev" ]; then
            boot_mb="$(LC_ALL=C df -Pm /boot 2>/dev/null | awk 'NR==2{print $4}' || echo "")"
            if [ -n "$boot_mb" ] && [ "$boot_mb" -lt "$min_boot" ] 2>/dev/null; then
                printf '\033[1;31m✗\033[0m Espaço livre insuficiente em /boot (%s MiB < %s MiB). Evitando initramfs truncado; limpe kernels antigos.\n' "$boot_mb" "$min_boot" >&2
                exit 1
            fi
        fi
    fi
}

run_pacman_syu_safe() {
    if [ -e /var/lib/pacman/db.lck ]; then
        printf '\033[1;31m✗\033[0m Banco do pacman ocupado (/var/lib/pacman/db.lck). Aguarde o outro gerenciador terminar.\n' >&2
        return 1
    fi
    local pac_log
    pac_log="$(mktemp "${XDG_RUNTIME_DIR:-/tmp}/soberano-pacman.XXXXXX")"
    if sudo pacman -Syu --noconfirm 2>&1 | tee "$pac_log"; then
        rm -f "$pac_log"
        return 0
    fi
    if grep -qiE 'invalid or corrupted package \(PGP signature\)|signature from .* is (invalid|unknown trust)|key could not be looked up' "$pac_log"; then
        warn "Assinatura PGP desatualizada detectada; atualizando keyring oficial e tentando pacman -Syu novamente..."
        local kr_pkgs=()
        pacman -Qq archlinux-keyring >/dev/null 2>&1 && kr_pkgs+=(archlinux-keyring)
        pacman -Qq cachyos-keyring >/dev/null 2>&1 && kr_pkgs+=(cachyos-keyring)
        if [ ${#kr_pkgs[@]} -gt 0 ] && sudo pacman -Sy --noconfirm "${kr_pkgs[@]}" && sudo pacman -Syu --noconfirm; then
            rm -f "$pac_log"
            return 0
        fi
    fi
    rm -f "$pac_log"
    return 1
}

diff_upgraded_packages() {
    local before_f="$1" after_f="$2"
    awk '
        NR==FNR { old[$1]=$2; next }
        { if (old[$1] != $2) print $1 }
    ' "$before_f" "$after_f"
}

warn_critical_pacnew() {
    local found=() p
    while IFS= read -r p; do
        [ -n "$p" ] && found+=("$p")
    done < <(find /etc /etc/pam.d /etc/greetd /etc/sudoers.d -maxdepth 2 -name '*.pacnew' 2>/dev/null | sort -u || true)
    if [ ${#found[@]} -gt 0 ]; then
        warn "Arquivo(s) .pacnew crítico(s) encontrado(s) — revise com pacdiff antes de reiniciar:"
        for p in "${found[@]}"; do
            printf '   • %s\n' "$p"
        done
    fi
}

# Preflight disk check before modifying packages (avoids truncated initramfs/half-upgrades)
check_disk_space_preflight "$MODE"

# Ensure /etc/makepkg.conf.d/10-soberano-native.conf stays calibrated before builds
if [ "$MODE" != "fast" ] && declare -F soberano_write_makepkg_native >/dev/null 2>&1; then
    soberano_write_makepkg_native
fi

AUR_FAILED=false
case "$MODE" in
    fast)
        info "[1/3] Atualizando pacotes oficiais (pacman -Syu)..."
        if [ "$USE_AUTO_HELPER_FAST" = true ]; then
            sudo -n /usr/local/libexec/soberano-sysup-helper --helper-pacman-syu
        else
            run_pacman_syu_safe
        fi
        if [ -n "$AUR_CMD" ]; then
            info "[2/3] Atualizando pacotes AUR ($AUR_CMD)..."
            if ! env "${NONINTERACTIVE_GIT_ENV[@]}" "$AUR_CMD" -Sua --noconfirm; then
                AUR_FAILED=true
                warn "Atualização AUR ($AUR_CMD) falhou; verifique pacotes pendentes para evitar quebra de ABI."
            fi
        fi
        info "[3/3] Sincronizando dotfiles Soberano..."
        SOBERANO_SKIP_LEGACY_PROMPT=1 SOBERANO_BUILD_MODE_OVERRIDE="binary" \
            bash "$DOTFILES_DIR/scripts/soberano-update.sh" || true
        ;;
    aur)
        info "[1/4] Atualizando pacotes oficiais (pacman -Syu)..."
        run_pacman_syu_safe
        if [ -n "$AUR_CMD" ] && [ ${#PENDING_AUR[@]} -gt 0 ]; then
            info "[2/4] Recompilando atualizações AUR nativamente para $CPU_ARCH..."
            if ! env "${NONINTERACTIVE_GIT_ENV[@]}" "$AUR_CMD" -Sua --rebuild --noconfirm \
                && ! env "${NONINTERACTIVE_GIT_ENV[@]}" "$AUR_CMD" -Sua --noconfirm; then
                AUR_FAILED=true
                warn "Recompilação AUR ($AUR_CMD) falhou; verifique pacotes pendentes para evitar quebra de ABI."
            fi
        else
            info "[2/4] Nenhuma atualização AUR pendente."
        fi
        info "[3/4] Sincronizando dotfiles Soberano antes da verificação nativa..."
        _pre_head="$(git -C "$DOTFILES_DIR" rev-parse HEAD 2>/dev/null || echo "")"
        SOBERANO_SKIP_LEGACY_PROMPT=1 SOBERANO_BUILD_MODE_OVERRIDE="partial" \
            bash "$DOTFILES_DIR/scripts/soberano-update.sh" || true
        info "[4/4] Validando suíte Rust local para $CPU_ARCH..."
        sync_native_rust_suite "$_pre_head"
        ;;
    source)
        info "[1/4] Sincronizando sistema e bibliotecas base (pacman -Syu) antes de compilar..."
        _q_before="$(mktemp)"
        _q_after="$(mktemp)"
        LC_ALL=C pacman -Q > "$_q_before" 2>/dev/null || true
        if ! run_pacman_syu_safe; then
            rm -f "$_q_before" "$_q_after"
            exit 1
        fi
        LC_ALL=C pacman -Q > "$_q_after" 2>/dev/null || true
        mapfile -t PENDING_REPO < <(diff_upgraded_packages "$_q_before" "$_q_after")
        rm -f "$_q_before" "$_q_after"

        BUILT_BASES=""
        if [ ${#PENDING_REPO[@]} -gt 0 ]; then
            info "[2/4] Recompilando pacotes selecionados do código-fonte para $CPU_ARCH (escopo: $SCOPE)..."
            for pkg in "${PENDING_REPO[@]}"; do
                if [ "$SCOPE" = "all" ] || is_in_desktop_scope "$pkg"; then
                    if is_heavy_source_excluded "$pkg"; then
                        continue
                    fi
                    IFS='|' read -r origin_kind origin_val < <(resolve_arch_origin "$pkg")
                    if [ "$origin_kind" = "NON_ARCH" ]; then
                        info "Pulando compilação de '$pkg' (repo '$origin_val' sem GitLab Arch); já atualizado via pacman."
                        continue
                    fi
                    base_pkg="${origin_val:-$pkg}"
                    if is_heavy_source_excluded "$base_pkg"; then
                        continue
                    fi
                    case " $BUILT_BASES " in
                        *" $base_pkg "*) continue ;;
                    esac
                    BUILT_BASES="$BUILT_BASES $base_pkg"
                    build_official_pkg_from_source "$pkg" || true
                fi
            done
        else
            info "[2/4] Pacotes oficiais já estão na última versão."
        fi

        if [ -n "$AUR_CMD" ] && [ ${#PENDING_AUR[@]} -gt 0 ]; then
            info "[3/4] Compilando atualizações AUR para $CPU_ARCH..."
            if ! env "${NONINTERACTIVE_GIT_ENV[@]}" "$AUR_CMD" -Sua --rebuild --noconfirm \
                && ! env "${NONINTERACTIVE_GIT_ENV[@]}" "$AUR_CMD" -Sua --noconfirm; then
                AUR_FAILED=true
                warn "Recompilação AUR ($AUR_CMD) falhou; verifique pacotes pendentes para evitar quebra de ABI."
            fi
        fi

        info "[4/4] Sincronizando dotfiles e validando suíte Rust Soberano nativa..."
        _pre_head="$(git -C "$DOTFILES_DIR" rev-parse HEAD 2>/dev/null || echo "")"
        SOBERANO_SKIP_LEGACY_PROMPT=1 SOBERANO_BUILD_MODE_OVERRIDE="source" \
            bash "$DOTFILES_DIR/scripts/soberano-update.sh" || true
        sync_native_rust_suite "$_pre_head"
        ;;
    *)
        echo "Modo inválido: $MODE (use fast, aur ou source)" >&2
        exit 1
        ;;
esac

warn_critical_pacnew

# Garante os backends leves do Soberano Files (7z AES-256, discos, SMB, AppImage) como explícitos
# antes da aposentadoria do nemo e da limpeza de órfãos (evita que `pacman -Rns nemo` leve gvfs/udisks2).
ensure_soberano_files_runtime_deps() {
    command -v pacman >/dev/null 2>&1 || return 0
    [ -x "$DOTFILES_DIR/scripts/soberano-files-rs" ] || return 0
    local _req=(7zip gvfs gvfs-smb udisks2 fuse2)
    local _missing=() _asdeps=() _p
    for _p in "${_req[@]}"; do
        if ! pacman -Qq "$_p" >/dev/null 2>&1; then
            pacman -Si "$_p" >/dev/null 2>&1 && _missing+=("$_p")
        elif pacman -Qdq "$_p" >/dev/null 2>&1; then
            _asdeps+=("$_p")
        fi
    done
    if [ ${#_asdeps[@]} -gt 0 ]; then
        sudo pacman -D --asexplicit --noconfirm "${_asdeps[@]}" >/dev/null 2>&1 || true
    fi
    if [ ${#_missing[@]} -gt 0 ]; then
        info "Instalando backends nativos do Soberano Files (${_missing[*]})..."
        sudo pacman -S --needed --noconfirm --asexplicit "${_missing[@]}" || true
    fi
}

if { [ -t 0 ] && [ -t 1 ]; } || [ "${SOBERANO_CLEANUP_FORCE_TTY:-0}" = "1" ]; then
    ensure_soberano_files_runtime_deps
fi

if [ -x "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" ] \
    && { { [ -t 0 ] && [ -t 1 ]; } || [ "${SOBERANO_CLEANUP_FORCE_TTY:-0}" = "1" ]; }; then
    _legacy_ready="$(bash "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" --list 2>/dev/null || true)"
    if [ -n "$_legacy_ready" ]; then
        info "Verificando pacotes legados substituídos pela suíte Rust Soberano..."
        bash "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" --only all || true
    fi
fi

if [ -x "$DOTFILES_DIR/scripts/soberano-cleanup-orphans.sh" ] \
    && { { [ -t 0 ] && [ -t 1 ]; } || [ "${SOBERANO_CLEANUP_FORCE_TTY:-0}" = "1" ]; }; then
    _orphans_ready="$(bash "$DOTFILES_DIR/scripts/soberano-cleanup-orphans.sh" --list 2>/dev/null || true)"
    if [ -n "$_orphans_ready" ]; then
        info "Verificando pacotes órfãos do sistema (pacman -Qdtq)..."
        bash "$DOTFILES_DIR/scripts/soberano-cleanup-orphans.sh" || true
    fi
fi

if [ "$AUR_FAILED" = true ]; then
    warn "Atualização Soberano ($MODE) concluída com aviso: falha em pacote(s) AUR."
else
    success "Atualização Soberano ($MODE) concluída com sucesso!"
fi
