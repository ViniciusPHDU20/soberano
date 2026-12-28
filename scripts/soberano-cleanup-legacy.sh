#!/usr/bin/env bash
# ==============================================================================
# Soberano — aposentadoria segura dos pacotes legados substituídos pela suíte Rust:
#   pavucontrol, hyprlock, swaylock, swaylock-effects, quickshell, fuzzel,
#   gnome-calculator, grim, slurp, swappy, hyprpicker, hyprpolkitagent,
#   wayle, wayle-bin, wayle-git, nemo (+ plugins exclusivos do nemo)
# Só remove um pacote antigo quando:
#   1. Ele está instalado e não é dependência de nenhum outro pacote (Required By = None).
#   2. O substituto nativo em Rust do Soberano está instalado e verificado saudável.
#
# Uso:
#   soberano-cleanup-legacy.sh [--list] [--yes] [--dry-run] [--only <pacote>|all]
# ==============================================================================
set -uo pipefail

YES=false
DRY=false
LIST_ONLY=false
TARGET="all"

while [ $# -gt 0 ]; do
    case "$1" in
        --yes|-y) YES=true ;;
        --dry-run|-n) DRY=true ;;
        --list) LIST_ONLY=true ;;
        --only) shift; TARGET="${1:-all}" ;;
        --only=*) TARGET="${1#--only=}" ;;
        -h|--help)
            cat <<'EOF'
soberano-cleanup-legacy — Remoção segura de legados substituídos pela suíte Rust Soberano
Uso:
  soberano-cleanup-legacy [--list] [--yes] [--dry-run] [--only <pacote>|all]
Pacotes elegíveis: pavucontrol, hyprlock, swaylock, swaylock-effects, quickshell,
                   fuzzel, gnome-calculator, grim, slurp, swappy, hyprpicker,
                   hyprpolkitagent, wayle, wayle-bin, wayle-git, nemo,
                   nemo-fileroller, nemo-preview, nemo-share, nemo-seahorse,
                   nemo-image-converter, nemo-terminal
EOF
            exit 0
            ;;
    esac
    shift
done

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
DOTFILES_DIR="$(cd "$(dirname "$SCRIPT_PATH")/.." && pwd)"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"

say() { printf '%s\n' "$*" >&2; }

command -v pacman >/dev/null 2>&1 || exit 0

NEMO_ONLY_PLUGINS=(nemo-fileroller nemo-preview nemo-share nemo-seahorse nemo-image-converter nemo-terminal)

is_nemo_only_plugin() {
    local x="$1" p
    for p in "${NEMO_ONLY_PLUGINS[@]}"; do
        [ "$x" = "$p" ] && return 0
    done
    return 1
}

pkg_required_by() {
    LC_ALL=C pacman -Qi "$1" 2>/dev/null | awk -F': ' '/^Required By/{print $2; exit}'
}

pkg_is_unneeded() {
    local pkg="$1"
    pacman -Qq "$pkg" >/dev/null 2>&1 || return 1
    local req
    req="$(pkg_required_by "$pkg")"
    if [ -z "$req" ] || [ "$req" = "None" ]; then
        return 0
    fi
    # Allow retiring `nemo` when every reverse-dependency is strictly an unneeded Nemo-only plugin
    # (never touches `nemo` if Cinnamon or any non-Nemo package depends on it).
    if [ "$pkg" = "nemo" ]; then
        local dep dep_req
        for dep in $req; do
            is_nemo_only_plugin "$dep" || return 1
            dep_req="$(pkg_required_by "$dep")"
            [ -z "$dep_req" ] || [ "$dep_req" = "None" ] || return 1
        done
        return 0
    fi
    return 1
}

replacement_ready() {
    local pkg="$1"
    case "$pkg" in
        pavucontrol)
            [ -x "$DOTFILES_DIR/scripts/soberano-audiod" ] || return 1
            [ -x "$DOTFILES_DIR/scripts/soberano-audiod-rs" ] || return 1
            WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$DOTFILES_DIR/scripts/soberano-audiod" --help >/dev/null 2>&1 || return 1
            WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$DOTFILES_DIR/scripts/soberano-audiod-rs" --help >/dev/null 2>&1 || return 1
            # In an active graphical session with PipeWire, require the daemon unit to be active or installed.
            if [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] && command -v systemctl >/dev/null 2>&1 \
                && systemctl --user is-active --quiet pipewire.service 2>/dev/null; then
                systemctl --user is-active --quiet soberano-audiod.service 2>/dev/null \
                    || [ -f "$CONFIG_DIR/systemd/user/soberano-audiod.service" ] || return 1
            fi
            return 0
            ;;
        hyprlock|swaylock|swaylock-effects)
            [ -x "$DOTFILES_DIR/scripts/soberano-lock-rs" ] || return 1
            WAYLAND_DISPLAY="" DISPLAY="" timeout 2 "$DOTFILES_DIR/scripts/soberano-lock-rs" --check >/dev/null 2>&1 || return 1
            return 0
            ;;
        quickshell)
            [ -x "$DOTFILES_DIR/scripts/soberano-overview-rs" ] || return 1
            ! pgrep -x qs >/dev/null 2>&1 || return 1
            return 0
            ;;
        fuzzel|gnome-calculator)
            [ -x "$DOTFILES_DIR/scripts/soberano-launcher-rs" ] || return 1
            WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$DOTFILES_DIR/scripts/soberano-launcher-rs" --version >/dev/null 2>&1 || return 1
            return 0
            ;;
        grim|slurp|swappy|hyprpicker)
            [ -x "$DOTFILES_DIR/scripts/soberano-shot-rs" ] || return 1
            WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$DOTFILES_DIR/scripts/soberano-shot-rs" --version >/dev/null 2>&1 || return 1
            return 0
            ;;
        hyprpolkitagent)
            [ -x "$DOTFILES_DIR/scripts/soberano-polkitd" ] || return 1
            [ -x "$DOTFILES_DIR/scripts/soberano-polkit-rs" ] || return 1
            WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$DOTFILES_DIR/scripts/soberano-polkitd" --version >/dev/null 2>&1 || return 1
            WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$DOTFILES_DIR/scripts/soberano-polkit-rs" --version >/dev/null 2>&1 || return 1
            if command -v systemctl >/dev/null 2>&1 && [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]; then
                systemctl --user is-active --quiet soberano-polkit.service 2>/dev/null \
                    || [ -f "$CONFIG_DIR/systemd/user/soberano-polkit.service" ] || return 1
            fi
            return 0
            ;;
        wayle|wayle-bin|wayle-git)
            [ -x "$DOTFILES_DIR/scripts/soberano-bar-rs" ] || return 1
            WAYLAND_DISPLAY="" DISPLAY="" timeout 2 "$DOTFILES_DIR/scripts/soberano-bar-rs" --check >/dev/null 2>&1 || return 1
            if command -v systemctl >/dev/null 2>&1 && [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]; then
                systemctl --user is-active --quiet soberano-bar.service 2>/dev/null \
                    || [ -f "$CONFIG_DIR/systemd/user/soberano-bar.service" ] || return 1
            fi
            return 0
            ;;
        nemo|nemo-fileroller|nemo-preview|nemo-share|nemo-seahorse|nemo-image-converter|nemo-terminal)
            [ -x "$DOTFILES_DIR/scripts/soberano-files-rs" ] || return 1
            WAYLAND_DISPLAY="" DISPLAY="" timeout 2 "$DOTFILES_DIR/scripts/soberano-files-rs" --version >/dev/null 2>&1 || return 1
            [ -f "$HOME/.local/share/applications/soberano-files.desktop" ] || return 1
            return 0
            ;;
        *)
            return 1
            ;;
    esac
}

case "$TARGET" in
    all)        CANDIDATES=(pavucontrol hyprlock swaylock swaylock-effects quickshell fuzzel gnome-calculator grim slurp swappy hyprpicker hyprpolkitagent wayle wayle-bin wayle-git nemo-fileroller nemo-preview nemo-share nemo-seahorse nemo-image-converter nemo-terminal nemo) ;;
    nemo)       CANDIDATES=(nemo-fileroller nemo-preview nemo-share nemo-seahorse nemo-image-converter nemo-terminal nemo) ;;
    pavucontrol|hyprlock|swaylock|swaylock-effects|quickshell|fuzzel|gnome-calculator|grim|slurp|swappy|hyprpicker|hyprpolkitagent|wayle|wayle-bin|wayle-git|nemo-fileroller|nemo-preview|nemo-share|nemo-seahorse|nemo-image-converter|nemo-terminal) CANDIDATES=("$TARGET") ;;
    *)          say "alvo desconhecido: $TARGET"; exit 2 ;;
esac

READY_PKGS=()
for pkg in "${CANDIDATES[@]}"; do
    if pkg_is_unneeded "$pkg" && replacement_ready "$pkg"; then
        READY_PKGS+=("$pkg")
    fi
done

if [ "$LIST_ONLY" = true ]; then
    for pkg in "${READY_PKGS[@]}"; do
        printf '%s\n' "$pkg"
    done
    exit 0
fi

if [ ${#READY_PKGS[@]} -eq 0 ]; then
    say "Nenhum pacote legado elegível para remoção segura."
    exit 0
fi

if [ "$DRY" = true ]; then
    say "[dry-run] sudo pacman -Rns --noconfirm ${READY_PKGS[*]}"
    exit 0
fi

mark_quickshell_dealt_if_present() {
    local p
    for p in "${READY_PKGS[@]}"; do
        if [ "$p" = "quickshell" ]; then
            local cdir="${XDG_CACHE_HOME:-$HOME/.cache}"
            mkdir -p "$cdir" 2>/dev/null || true
            : > "$cdir/soberano-quickshell-hinted" 2>/dev/null || true
            : > "$cdir/soberano-quickshell-offered" 2>/dev/null || true
            break
        fi
    done
}

if [ "$YES" != true ]; then
    printf 'Remover pacote(s) legado(s) substituídos pela suíte Soberano (%s)? [s/N] ' "${READY_PKGS[*]}" >&2
    read -r answer || true
    case "${answer:-}" in
        s|S|y|Y) ;;
        *) mark_quickshell_dealt_if_present; say "Mantido sem alterações."; exit 0 ;;
    esac
fi

mark_quickshell_dealt_if_present

# Stop legacy polkit agent / file manager and protect shared files backends before pacman -Rns
for _p in "${READY_PKGS[@]}"; do
    if [ "$_p" = "hyprpolkitagent" ] && command -v systemctl >/dev/null 2>&1; then
        systemctl --user disable --now hyprpolkitagent.service >/dev/null 2>&1 || true
        pkill -f /usr/lib/hyprpolkitagent/hyprpolkitagent >/dev/null 2>&1 || true
    elif [ "$_p" = "nemo" ]; then
        # Preserve gvfs/udisks2 explicitly BEFORE `pacman -Rns nemo` so Trash, disks and SFTP/SMB never break
        _keep_exp=()
        for _dep in 7zip gvfs gvfs-smb udisks2 fuse2; do
            pacman -Qq "$_dep" >/dev/null 2>&1 && _keep_exp+=("$_dep")
        done
        [ ${#_keep_exp[@]} -gt 0 ] && sudo pacman -D --asexplicit --noconfirm "${_keep_exp[@]}" >/dev/null 2>&1 || true
        sudo pacman -S --needed --noconfirm --asexplicit 7zip gvfs gvfs-smb udisks2 fuse2 >/dev/null 2>&1 || true
        pkill -x nemo >/dev/null 2>&1 || true
    fi
done

if ! sudo pacman -Rns --noconfirm "${READY_PKGS[@]}"; then
    rc=0
    for _p in "${READY_PKGS[@]}"; do
        if pacman -Qq "$_p" >/dev/null 2>&1; then
            sudo pacman -Rns --noconfirm "$_p" || rc=1
        fi
    done
    exit "$rc"
fi
