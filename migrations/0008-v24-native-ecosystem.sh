#!/usr/bin/env bash
# 0008 — transição para o ecossistema nativo v2.4 (system.conf, Polkit, Audio, Lock, units)
# Migra instalações anteriores (v2.1–v2.3) de forma 100% silenciosa e idempotente,
# sem sudo nem prompts: converte build-profile.env antigo para system.conf, semeia
# configs ausentes de áudio/bloqueio, desativa hyprpolkitagent e habilita as units v2.4.
set -uo pipefail

DOTFILES_DIR="${DOTFILES_DIR:-$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)}"
CONFIG_DIR="${CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}}"

say() { printf '%s\n' "$*"; }

# 1. Migrar build-profile.env legado -> system.conf unificado (nunca sobrescreve system.conf existente)
SYS_CONF="$CONFIG_DIR/soberano/system.conf"
OLD_PROF="$CONFIG_DIR/soberano/build-profile.env"
if [ ! -f "$SYS_CONF" ] && [ -f "$OLD_PROF" ]; then
    inst_prof="$(grep -m1 '^INSTALL_PROFILE=' "$OLD_PROF" 2>/dev/null | cut -d= -f2 | tr -d '"' || echo 'full')"
    bld_mode="$(grep -m1 '^BUILD_MODE=' "$OLD_PROF" 2>/dev/null | cut -d= -f2 | tr -d '"' || echo 'binary')"
    [ -n "$inst_prof" ] || inst_prof="full"
    case "$bld_mode" in
        source)      sys_def="source" ;;
        partial|aur) bld_mode="partial"; sys_def="aur" ;;
        *)           bld_mode="binary";  sys_def="fast" ;;
    esac
    auto_mode="periodic"
    if command -v systemctl >/dev/null 2>&1 \
        && ! systemctl --user is-enabled --quiet soberano-autoupdate.timer 2>/dev/null; then
        auto_mode="manual"
    fi
    mkdir -p "$CONFIG_DIR/soberano"
    cat > "$SYS_CONF" << EOF
# Migrado automaticamente de build-profile.env (migration 0008)
INSTALL_PROFILE="${inst_prof}"
BUILD_MODE="${bld_mode}"
SYSUP_DEFAULT_MODE="${sys_def}"
SYSUP_REBUILD_SCOPE="desktop"
AUTO_UPDATE_MODE="${auto_mode}"
AUTO_UPDATE_TIME="04:00"
AUTO_UPDATE_NOTIFY_SYS="true"
EOF
    say "system.conf migrado a partir de build-profile.env (mode=${bld_mode} -> ${sys_def})"
fi

# 2. Semear configs padrão de áudio PipeWire se ausentes (nunca sobrescreve)
if [ ! -f "$CONFIG_DIR/soberano/audio/config.toml" ] \
    && [ -f "$DOTFILES_DIR/tools/soberano-audiod-rs/config.example.toml" ]; then
    mkdir -p "$CONFIG_DIR/soberano/audio/scenes"
    cp "$DOTFILES_DIR/tools/soberano-audiod-rs/config.example.toml" "$CONFIG_DIR/soberano/audio/config.toml"
    say "config padrão do soberano-audiod semeado"
fi
if [ ! -f "$CONFIG_DIR/soberano/audio/scenes/default.toml" ] \
    && [ -f "$DOTFILES_DIR/tools/soberano-audiod-rs/scenes/default.toml" ]; then
    mkdir -p "$CONFIG_DIR/soberano/audio/scenes"
    cp "$DOTFILES_DIR/tools/soberano-audiod-rs/scenes/default.toml" "$CONFIG_DIR/soberano/audio/scenes/default.toml"
fi

# 3. Semear config do soberano-lock se ausente, escolhendo serviço PAM garantidamente presente
if [ ! -f "$CONFIG_DIR/soberano-lock/config.toml" ]; then
    pam_svc="vlock"
    [ -f /etc/pam.d/soberano-lock ] && pam_svc="soberano-lock"
    mkdir -p "$CONFIG_DIR/soberano-lock"
    cat > "$CONFIG_DIR/soberano-lock/config.toml" << EOF
# Semeado automaticamente pela migration 0008
[profile]
theme = "auto"

[auth]
service = "${pam_svc}"
EOF
    say "soberano-lock/config.toml semeado (PAM=${pam_svc})"
fi

# 4. Aposentar hyprpolkitagent.service e habilitar units systemd de usuário da v2.4
if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    if systemctl --user is-enabled --quiet hyprpolkitagent.service 2>/dev/null \
        || systemctl --user is-active --quiet hyprpolkitagent.service 2>/dev/null; then
        systemctl --user disable --now hyprpolkitagent.service >/dev/null 2>&1 || true
        say "hyprpolkitagent.service desativado"
    fi
    pkill -f '/usr/lib/hyprpolkitagent/hyprpolkitagent' >/dev/null 2>&1 || true

    for unit in soberano-polkit.service soberano-audiod.service soberano-soundd.service awww-daemon.service; do
        [ -f "$CONFIG_DIR/systemd/user/$unit" ] || continue
        systemctl --user enable "$unit" >/dev/null 2>&1 || true
    done

    if [ -n "${WAYLAND_DISPLAY:-}${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
        if [ -f "$CONFIG_DIR/systemd/user/soberano-polkit.service" ] \
            && ! systemctl --user is-active --quiet soberano-polkit.service 2>/dev/null; then
            systemctl --user reset-failed soberano-polkit.service >/dev/null 2>&1 || true
            systemctl --user start soberano-polkit.service >/dev/null 2>&1 || true
            say "soberano-polkit.service iniciado"
        fi
    fi
fi

# 5. Remover symlinks quebrados em ~/.local/bin que apontavam para dentro do DOTFILES_DIR
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
if [ -d "$BIN_DIR" ]; then
    for link in "$BIN_DIR"/*; do
        [ -L "$link" ] || continue
        [ -e "$link" ] && continue
        target="$(readlink "$link" 2>/dev/null || true)"
        case "$target" in
            "$DOTFILES_DIR"/*)
                rm -f "$link"
                say "symlink quebrado removido: $link"
                ;;
        esac
    done
fi

exit 0
