#!/usr/bin/env bash
# ==============================================================================
# Soberano Native Tool Suite - Machine-Optimized Compiler
# Compiles custom Rust GUI engines specifically tailored to the client's CPU
# Flags: -C target-cpu=native (Cargo.toml release: opt-level=3, lto, strip)
#
# Usage:
#   build.sh [--force|-f] [--if-stale] [--if-broken] [--no-sudo] [--clean] [--portable] [--only crate1[,crate2...]]
# ==============================================================================
set -euo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_PATH")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

# Colors
C_RESET="\033[0m"
C_BOLD="\033[1m"
C_ACCENT="\033[38;2;209;128;115m"
C_GREEN="\033[38;2;140;213;176m"
C_YELLOW="\033[38;2;224;196;108m"
C_RED="\033[38;2;255;180;171m"

log_info()    { printf "${C_ACCENT}::${C_RESET} ${C_BOLD}%s${C_RESET}\n" "$1"; }
log_success() { printf "${C_GREEN}✓${C_RESET} ${C_BOLD}%s${C_RESET}\n" "$1"; }
log_warn()    { printf "${C_YELLOW}!${C_RESET} ${C_BOLD}%s${C_RESET}\n" "$1"; }
log_err()     { printf "${C_RED}✗${C_RESET} ${C_BOLD}%s${C_RESET}\n" "$1" >&2; }

ALL_CRATES=("wallpaper-picker-rs" "soberano-lwe-mouse-shim" "display-picker-rs" "soberano-cockpit-bar-rs" "soberano-draft-ruler-rs" "soberano-theme-hud-rs" "soberano-theme-rs" "soberano-overview-rs" "soberano-soundd-rs" "soberano-keybinds-rs" "soberano-hardware-menu-rs" "soberano-wallpaper-watcher-rs" "soberano-dashboard-rs" "soberano-cursors-gen-rs" "soberano-sysup-rs" "soberano-power-rs" "soberano-sounds-gen-rs" "soberano-lock-rs" "soberano-audiod-rs" "soberano-launcher-rs" "soberano-shot-rs" "soberano-polkit-rs" "soberano-session-rs" "soberano-bar-rs" "soberano-files-rs" "soberano-welcome-rs" "soberano-bigpicture-rs")
FORCE=false
IF_STALE=false
IF_BROKEN=false
NO_SUDO=false
CLEAN_AFTER=false
PORTABLE=false
EXPLICIT_ONLY=false
SELECTED_CRATES=()

while [ $# -gt 0 ]; do
    case "$1" in
        --force|-f)
            FORCE=true
            ;;
        --if-stale)
            IF_STALE=true
            ;;
        --if-broken)
            IF_BROKEN=true
            ;;
        --no-sudo)
            NO_SUDO=true
            ;;
        --clean)
            CLEAN_AFTER=true
            ;;
        --portable)
            PORTABLE=true
            FORCE=true
            ;;
        --only)
            EXPLICIT_ONLY=true
            shift
            if [ $# -gt 0 ] && [ -n "$1" ]; then
                IFS=',' read -ra _parts <<< "$1"
                for p in "${_parts[@]}"; do
                    [ -n "$p" ] && SELECTED_CRATES+=("$p")
                done
            fi
            ;;
        --only=*)
            EXPLICIT_ONLY=true
            IFS=',' read -ra _parts <<< "${1#--only=}"
            for p in "${_parts[@]}"; do
                [ -n "$p" ] && SELECTED_CRATES+=("$p")
            done
            ;;
    esac
    shift
done

# Include optional crates when enabled in features.conf or building portable release
_STEAM_FEATURES_CONF="${XDG_CONFIG_HOME:-$HOME/.config}/soberano/features.conf"
if [ "$PORTABLE" = true ] || { [ -f "$_STEAM_FEATURES_CONF" ] && grep -qxE 'SOBERANO_STEAM=(enabled|true|1|on)' "$_STEAM_FEATURES_CONF" 2>/dev/null; }; then
    ALL_CRATES+=("soberano-steam-rs")
fi
if [ "$PORTABLE" = true ] || { [ -f "$_STEAM_FEATURES_CONF" ] && grep -qxE 'SOBERANO_EAC_SANDBOX=(enabled|true|1|on)' "$_STEAM_FEATURES_CONF" 2>/dev/null; }; then
    ALL_CRATES+=("soberano-eac-sandbox")
fi

# Default mode: interactive terminal rebuilds all; non-interactive defaults to --if-stale
if [ ${#SELECTED_CRATES[@]} -eq 0 ]; then
    SELECTED_CRATES=("${ALL_CRATES[@]}")
    if [ "$FORCE" = false ] && [ "$IF_STALE" = false ] && [ "$IF_BROKEN" = false ]; then
        if [ ! -t 0 ] || [ ! -t 1 ]; then
            IF_STALE=true
        else
            FORCE=true
        fi
    fi
else
    # Explicit --only always builds the requested crates unless --if-stale/--if-broken was also passed
    if [ "$IF_STALE" = false ] && [ "$IF_BROKEN" = false ]; then
        FORCE=true
    fi
fi

is_binary_broken() {
    local bin_path="$1"
    if [ ! -x "$bin_path" ]; then
        return 0
    fi
    local rc=0
    WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$bin_path" --help >/dev/null 2>&1 || rc=$?
    # 126 = Exec format error (e.g. x86-64 ELF on aarch64), 127 = missing loader/lib,
    # 132 = SIGILL (incompatible CPU instructions), 139 = SIGSEGV
    if [ "$rc" -eq 126 ] || [ "$rc" -eq 127 ] || [ "$rc" -eq 132 ] || [ "$rc" -eq 139 ]; then
        return 0
    fi
    return 1
}

crate_output_path() {
    local crate="$1"
    if [ "$crate" = "soberano-lwe-mouse-shim" ]; then
        printf '%s/scripts/libsoberano_lwe_mouse.so' "$DOTFILES_DIR"
    else
        printf '%s/scripts/%s' "$DOTFILES_DIR" "$crate"
    fi
}

crate_needs_build() {
    local crate="$1"
    local src_dir="$SCRIPT_DIR/$crate"
    local bin_path
    bin_path="$(crate_output_path "$crate")"

    [ -d "$src_dir" ] || return 1
    if [ "$FORCE" = true ]; then
        return 0
    fi
    if [ "$crate" = "soberano-lwe-mouse-shim" ]; then
        [ -s "$bin_path" ] || return 0
    elif is_binary_broken "$bin_path"; then
        return 0
    fi
    # *soberano-audiod-rs ships two binaries: the GTK GUI/CLI (`soberano-audiod-rs`) and
    #  the headless daemon (`soberano-audiod`, built --no-default-features). Rebuild when
    #  either output is missing.*
    if [ "$crate" = "soberano-audiod-rs" ] && [ ! -x "$DOTFILES_DIR/scripts/soberano-audiod" ]; then
        return 0
    fi
    # *soberano-polkit-rs ships both the GTK4 dialog (`soberano-polkit-rs`) and the
    #  headless GIO D-Bus daemon (`soberano-polkitd`).*
    if [ "$crate" = "soberano-polkit-rs" ] && [ ! -x "$DOTFILES_DIR/scripts/soberano-polkitd" ]; then
        return 0
    fi
    # *soberano-eac-sandbox ships both the GTK4 manager/HUD (`soberano-eac-sandbox`) and
    #  the privileged Polkit helper (`soberano-eac-helper`).*
    if [ "$crate" = "soberano-eac-sandbox" ] && [ ! -x "$DOTFILES_DIR/scripts/soberano-eac-helper" ]; then
        return 0
    fi
    # In --if-broken mode (used by install.sh --binary), trust healthy precompiled binaries
    # even if git checkout wrote tools/*/src milliseconds after scripts/*-rs.
    if [ "$IF_BROKEN" = true ]; then
        return 1
    fi
    # Check if any source or manifest file is newer than the compiled binary
    if find "$src_dir/src" "$src_dir/Cargo.toml" "$src_dir/Cargo.lock" -maxdepth 4 -type f -newer "$bin_path" 2>/dev/null | grep -q .; then
        return 0
    fi
    # Also rebuild when shared internal library crates (e.g. soberano-theme-style) change
    if grep -q 'soberano-theme-style' "$src_dir/Cargo.toml" 2>/dev/null && [ -d "$SCRIPT_DIR/soberano-theme-style" ]; then
        if find "$SCRIPT_DIR/soberano-theme-style/src" "$SCRIPT_DIR/soberano-theme-style/Cargo.toml" -maxdepth 4 -type f -newer "$bin_path" 2>/dev/null | grep -q .; then
            return 0
        fi
    fi
    return 1
}

link_crate_binaries() {
    local crate="$1"
    [ "$crate" = "soberano-lwe-mouse-shim" ] && return 0
    local bin_path="$DOTFILES_DIR/scripts/$crate"
    [ -x "$bin_path" ] || return 0
    # Strictly opt-in crates: never leak ~/.local/bin symlinks when disabled (e.g. during --portable builds)
    if [ "$crate" = "soberano-eac-sandbox" ]; then
        if [ -f "$_STEAM_FEATURES_CONF" ] && grep -qxE 'SOBERANO_EAC_SANDBOX=(enabled|true|1|on)' "$_STEAM_FEATURES_CONF" 2>/dev/null; then
            ln -sf "$bin_path" "$HOME/.local/bin/soberano-eac-sandbox"
            [ -x "$DOTFILES_DIR/scripts/soberano-eac-helper" ] && ln -sf "$DOTFILES_DIR/scripts/soberano-eac-helper" "$HOME/.local/bin/soberano-eac-helper"
        fi
        return 0
    fi
    if [ "$crate" = "soberano-steam-rs" ]; then
        if [ -f "$_STEAM_FEATURES_CONF" ] && grep -qxE 'SOBERANO_STEAM=(enabled|true|1|on)' "$_STEAM_FEATURES_CONF" 2>/dev/null; then
            ln -sf "$bin_path" "$HOME/.local/bin/soberano-steam-rs"
            ln -sf "$bin_path" "$HOME/.local/bin/soberano-steam"
        fi
        return 0
    fi
    ln -sf "$bin_path" "$HOME/.local/bin/$crate"
    if [ "$crate" = "display-picker-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-monitors"
        ln -sf "$bin_path" "$HOME/.local/bin/monitor-select"
    elif [ "$crate" = "soberano-hardware-menu-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-hardware-menu"
    elif [ "$crate" = "soberano-dashboard-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-dashboard"
    elif [ "$crate" = "soberano-sysup-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-sysup"
    elif [ "$crate" = "soberano-theme-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-theme"
    elif [ "$crate" = "soberano-power-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-power"
    elif [ "$crate" = "soberano-sounds-gen-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-sounds-gen"
    elif [ "$crate" = "soberano-lock-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-lock"
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-greeter"
    elif [ "$crate" = "soberano-overview-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-switcher"
    elif [ "$crate" = "soberano-launcher-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-launcher"
    elif [ "$crate" = "soberano-shot-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-shot"
    elif [ "$crate" = "soberano-polkit-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-polkit"
        [ -x "$DOTFILES_DIR/scripts/soberano-polkitd" ] && ln -sf "$DOTFILES_DIR/scripts/soberano-polkitd" "$HOME/.local/bin/soberano-polkitd"
    elif [ "$crate" = "soberano-session-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-session"
    elif [ "$crate" = "soberano-bar-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-bar"
    elif [ "$crate" = "soberano-files-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-files"
    elif [ "$crate" = "soberano-welcome-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-welcome"
    elif [ "$crate" = "soberano-steam-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-steam"
    elif [ "$crate" = "soberano-bigpicture-rs" ]; then
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-bigpicture"
    elif [ "$crate" = "soberano-audiod-rs" ]; then
        # *`soberano-audiod` is the headless daemon/CLI (no GTK4 in its link line);
        #  `soberano-audio` is the GTK4 GUI.*
        ln -sf "$DOTFILES_DIR/scripts/soberano-audiod" "$HOME/.local/bin/soberano-audiod"
        ln -sf "$bin_path" "$HOME/.local/bin/soberano-audio"
    fi
}

mkdir -p "$HOME/.local/bin" "$DOTFILES_DIR/scripts"

TO_BUILD=()
for crate in "${SELECTED_CRATES[@]}"; do
    if crate_needs_build "$crate"; then
        TO_BUILD+=("$crate")
    else
        link_crate_binaries "$crate"
    fi
done

if [ ${#TO_BUILD[@]} -eq 0 ]; then
    log_success "Ferramentas nativas já atualizadas e compatíveis com esta CPU."
    exit 0
fi

# 1. Detect Host Microarchitecture & Anti-OOM Safe Jobs
if [ "$PORTABLE" = true ]; then
    HOST_ARCH="$(uname -m)"
    CPU_MODEL="Portable x86-64 Baseline (Distribuição Git)"
    CPU_ARCH="x86-64"
    CPU_CORES=$(nproc 2>/dev/null || echo 4)
    SAFE_JOBS="$CPU_CORES"
    CPU_SIMD="SSE2 (Universal x86-64)"
    if command -v ld.lld >/dev/null 2>&1; then
        FAST_LINKER="lld"
        OPTIMIZED_RUSTFLAGS="-C target-cpu=x86-64 -C link-arg=-fuse-ld=lld"
    else
        FAST_LINKER="ld (padrão)"
        OPTIMIZED_RUSTFLAGS="-C target-cpu=x86-64"
    fi
elif [ -f "$DOTFILES_DIR/scripts/soberano-cpu-env.sh" ]; then
    # shellcheck disable=SC1091
    source "$DOTFILES_DIR/scripts/soberano-cpu-env.sh"
    soberano_detect_env
else
    HOST_ARCH="$(uname -m)"
    CPU_MODEL=$(grep -m1 "model name" /proc/cpuinfo | cut -d: -f2 | xargs 2>/dev/null || echo "Processador Nativo")
    CPU_CORES=$(nproc 2>/dev/null || echo 4)
    SAFE_JOBS="$CPU_CORES"
    CPU_SIMD="Padrão"
    FAST_LINKER="ld (padrão)"
    OPTIMIZED_RUSTFLAGS="-C target-cpu=native"
fi

log_info "Alvo de Compilação Nativa (${TO_BUILD[*]}):"
printf "   • Arquitetura: %s (%s)\n" "$HOST_ARCH" "${CPU_ARCH:-native}"
printf "   • CPU:         %s (%s threads, usando -j%s)\n" "$CPU_MODEL" "$CPU_CORES" "$SAFE_JOBS"
printf "   • Vetores:     %s\n" "${CPU_SIMD:-Padrão}"
printf "   • Linker:      %s\n" "$FAST_LINKER"
printf "   • RUSTFLAGS:   %s\n\n" "$OPTIMIZED_RUSTFLAGS"

# 2. Check Compiler Toolchain & GTK4 Development Libraries (never hang on sudo in background)
MISSING_PKGS=()
if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
    MISSING_PKGS+=("rust")
fi
for pkg in gtk4 gtk4-layer-shell; do
    if ! pacman -Q "$pkg" >/dev/null 2>&1; then
        MISSING_PKGS+=("$pkg")
    fi
done
if printf '%s\n' "${TO_BUILD[@]}" | grep -qx 'soberano-lock-rs'; then
    for pkg in pam pkgconf; do
        if ! pacman -Q "$pkg" >/dev/null 2>&1; then
            MISSING_PKGS+=("$pkg")
        fi
    done
fi
if printf '%s\n' "${TO_BUILD[@]}" | grep -qx 'soberano-audiod-rs'; then
    if ! pacman -Q pkgconf >/dev/null 2>&1; then
        MISSING_PKGS+=("pkgconf")
    fi
    # *pipewire-rs builds pipewire-sys through bindgen, which dlopens libclang at build time.*
    if ! pacman -Q clang >/dev/null 2>&1; then
        MISSING_PKGS+=("clang")
    fi
    if ! command -v pkg-config >/dev/null 2>&1 || ! pkg-config --exists libpipewire-0.3; then
        MISSING_PKGS+=("libpipewire")
    fi
fi

if [ ${#MISSING_PKGS[@]} -gt 0 ]; then
    if [ "$NO_SUDO" = true ] || [ ! -t 0 ]; then
        log_err "Dependências ausentes para compilação em segundo plano (${MISSING_PKGS[*]}). Instale via: sudo pacman -S --needed ${MISSING_PKGS[*]}"
        exit 1
    fi
    if command -v pacman >/dev/null 2>&1; then
        log_warn "Instalando dependências de compilação (${MISSING_PKGS[*]})..."
        sudo pacman -S --needed --noconfirm "${MISSING_PKGS[@]}"
    fi
fi

export RUSTFLAGS="$OPTIMIZED_RUSTFLAGS"
export CARGO_BUILD_JOBS="$SAFE_JOBS"
# Shared target dir across all crates: compiles gtk4/cairo/glib ONCE instead of 14x (~6.4 GB -> ~1 GB)
SHARED_TARGET_DIR="${CARGO_TARGET_DIR:-$SCRIPT_DIR/.target}"
export CARGO_TARGET_DIR="$SHARED_TARGET_DIR"

# 3. Compile Selected Crates
for crate in "${TO_BUILD[@]}"; do
    src_dir="$SCRIPT_DIR/$crate"
    if [ -d "$src_dir" ]; then
        log_info "Compilando $crate com otimizações de microarquitetura nativa..."
        (
            cd "$src_dir"
            if [ "$crate" = "soberano-audiod-rs" ]; then
                # *Two binaries from one crate: the GUI/CLI with the `gui` feature, and the
                #  headless daemon built with --no-default-features so GTK4/GLib/EGL never
                #  enter its link line (systemd runs the headless one).*
                cargo build --release --quiet --bin soberano-audiod-rs
                cargo build --release --quiet --no-default-features --bin soberano-audiod
            elif [ "$crate" = "soberano-polkit-rs" ]; then
                # *Split Polkit architecture: 1.1 MB PSS headless GIO D-Bus daemon (`soberano-polkitd`)
                #  with zero GTK4 linkage + ephemeral 48-theme GTK4 dialog (`soberano-polkit-rs`).*
                cargo build --release --quiet --bin soberano-polkit-rs
                cargo build --release --quiet --no-default-features --bin soberano-polkitd
            else
                cargo build --release --quiet
            fi
        )
        if [ "$crate" = "soberano-lwe-mouse-shim" ]; then
            _tmp_bin="$DOTFILES_DIR/scripts/.libsoberano_lwe_mouse.so.tmp.$$"
            install -m 0755 "$SHARED_TARGET_DIR/release/libsoberano_lwe_mouse.so" "$_tmp_bin"
            mv -f "$_tmp_bin" "$DOTFILES_DIR/scripts/libsoberano_lwe_mouse.so"
        elif [ "$crate" = "soberano-audiod-rs" ]; then
            _tmp_bin="$DOTFILES_DIR/scripts/.soberano-audiod-rs.tmp.$$"
            install -m 0755 "$SHARED_TARGET_DIR/release/soberano-audiod-rs" "$_tmp_bin"
            mv -f "$_tmp_bin" "$DOTFILES_DIR/scripts/soberano-audiod-rs"
            _tmp_bin="$DOTFILES_DIR/scripts/.soberano-audiod.tmp.$$"
            install -m 0755 "$SHARED_TARGET_DIR/release/soberano-audiod" "$_tmp_bin"
            mv -f "$_tmp_bin" "$DOTFILES_DIR/scripts/soberano-audiod"
            link_crate_binaries "$crate"
        elif [ "$crate" = "soberano-polkit-rs" ]; then
            _tmp_bin="$DOTFILES_DIR/scripts/.soberano-polkit-rs.tmp.$$"
            install -m 0755 "$SHARED_TARGET_DIR/release/soberano-polkit-rs" "$_tmp_bin"
            mv -f "$_tmp_bin" "$DOTFILES_DIR/scripts/soberano-polkit-rs"
            _tmp_bin="$DOTFILES_DIR/scripts/.soberano-polkitd.tmp.$$"
            install -m 0755 "$SHARED_TARGET_DIR/release/soberano-polkitd" "$_tmp_bin"
            mv -f "$_tmp_bin" "$DOTFILES_DIR/scripts/soberano-polkitd"
            link_crate_binaries "$crate"
        elif [ "$crate" = "soberano-eac-sandbox" ]; then
            _tmp_bin="$DOTFILES_DIR/scripts/.soberano-eac-sandbox.tmp.$$"
            install -m 0755 "$SHARED_TARGET_DIR/release/soberano-eac-sandbox" "$_tmp_bin"
            mv -f "$_tmp_bin" "$DOTFILES_DIR/scripts/soberano-eac-sandbox"
            _tmp_bin="$DOTFILES_DIR/scripts/.soberano-eac-helper.tmp.$$"
            install -m 0755 "$SHARED_TARGET_DIR/release/soberano-eac-helper" "$_tmp_bin"
            mv -f "$_tmp_bin" "$DOTFILES_DIR/scripts/soberano-eac-helper"
            link_crate_binaries "$crate"
        else
            _tmp_bin="$DOTFILES_DIR/scripts/.${crate}.tmp.$$"
            install -m 0755 "$SHARED_TARGET_DIR/release/$crate" "$_tmp_bin"
            mv -f "$_tmp_bin" "$DOTFILES_DIR/scripts/$crate"
            link_crate_binaries "$crate"
        fi
        log_success "$crate compilado e instalado com sucesso."
    fi
done

if [ "$CLEAN_AFTER" = true ]; then
    rm -rf "$SHARED_TARGET_DIR" "$SCRIPT_DIR"/*/target
    log_info "Caches Cargo removidos (--clean)."
fi

# Record native full-suite build stamp so soberano-sysup-run can skip redundant full rebuilds
if [ "$PORTABLE" = false ] && [ "$EXPLICIT_ONLY" = false ]; then
    _stamp_dir="${XDG_STATE_HOME:-$HOME/.local/state}/soberano"
    mkdir -p "$_stamp_dir" 2>/dev/null || true
    _stamp_commit="$(git -C "$DOTFILES_DIR" rev-parse HEAD 2>/dev/null || echo unknown)"
    _stamp_rustc="$(rustc --version 2>/dev/null || echo unknown)"
    printf 'COMMIT=%s\nCPU_ARCH=%s\nRUSTC=%s\n' "$_stamp_commit" "${CPU_ARCH:-native}" "$_stamp_rustc" \
        > "$_stamp_dir/native-build.stamp" 2>/dev/null || true
fi

printf "\n"
log_success "Todas as ferramentas nativas selecionadas foram construídas para a máquina do cliente!"
