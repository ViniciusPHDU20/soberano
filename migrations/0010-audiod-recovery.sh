#!/usr/bin/env bash
# Recupera o soberano-audiod em sistemas onde o serviço está ativo/habilitado e
# mapeando um binário antigo ou degradado — respeitando estritamente o opt-out
# quando o usuário desabilitou/mascarou o serviço manualmente.
set -uo pipefail

DOTFILES_DIR="${DOTFILES_DIR:-$HOME/dotfiles}"
CONFIG_DIR="${CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}}"
RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
BIN="$DOTFILES_DIR/scripts/soberano-audiod"
UNIT="$CONFIG_DIR/systemd/user/soberano-audiod.service"

[ -x "$BIN" ] || exit 0
command -v systemctl >/dev/null 2>&1 || exit 0
[ -f "$UNIT" ] || exit 0

# Respeitar opt-out explícito do usuário (disabled/masked ou sentinel ~/.config/soberano/audio/disabled).
enabled_state="$(systemctl --user is-enabled soberano-audiod.service 2>/dev/null || true)"
is_active=0
systemctl --user is-active --quiet soberano-audiod.service 2>/dev/null && is_active=1
if [ -f "$CONFIG_DIR/soberano/audio/disabled" ] \
    || [ "$enabled_state" = "masked" ] \
    || [ "$enabled_state" = "masked-runtime" ] \
    || { [ "$enabled_state" = "disabled" ] && [ "$is_active" -eq 0 ]; }; then
    exit 0
fi

# PipeWire pode estar ativo via unidade systemd, socket da sessão ou processo direto.
pw_up=0
if systemctl --user is-active --quiet pipewire.service 2>/dev/null; then
    pw_up=1
elif [ -S "$RUNTIME_DIR/pipewire-0" ] \
    || pgrep -u "$(id -u)" -x pipewire >/dev/null 2>&1; then
    pw_up=1
fi
[ "$pw_up" -eq 1 ] || exit 0

systemctl --user reset-failed soberano-audiod.service >/dev/null 2>&1 || true

need_restart=0
if [ "$is_active" -eq 1 ]; then
    pid="$(systemctl --user show -p MainPID --value soberano-audiod.service 2>/dev/null | tr -d '[:space:]' || true)"
    if [ -n "$pid" ] && [ "$pid" != "0" ] && [ -e "/proc/$pid/exe" ]; then
        proc_key="$(stat -Lc '%d:%i' "/proc/$pid/exe" 2>/dev/null || true)"
        bin_key="$(stat -Lc '%d:%i' "$BIN" 2>/dev/null || true)"
        if [ -n "$bin_key" ] && [ "$proc_key" != "$bin_key" ]; then
            need_restart=1
        fi
    else
        need_restart=1
    fi
    if [ "$need_restart" -eq 0 ]; then
        if status_json="$(timeout 2 "$BIN" --json status 2>/dev/null)"; then
            case "$status_json" in
                *'"degraded": true'*) need_restart=1 ;;
            esac
        else
            need_restart=1
        fi
    fi
else
    need_restart=1
fi

if [ "$need_restart" -eq 1 ]; then
    systemctl --user restart soberano-audiod.service >/dev/null 2>&1 || true
    # Dá tempo curto para o socket aparecer antes de o post_pull seguir; não falha a
    # migração se o daemon ainda estiver subindo (o próprio serviço e o doctor acompanham).
    sleep 0.3
fi
exit 0
