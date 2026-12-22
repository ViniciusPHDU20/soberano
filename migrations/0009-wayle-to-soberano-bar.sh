#!/usr/bin/env bash
# Migra usuários de v2.1-v2.4.5 do wayle.service para o shell nativo soberano-bar.service (0 GPU FDs)
set -uo pipefail

DOTFILES_DIR="${DOTFILES_DIR:-$HOME/dotfiles}"
CONFIG_DIR="${CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}}"

mkdir -p "$HOME/.local/bin" "$CONFIG_DIR/systemd/user" 2>/dev/null || true

if [ -x "$DOTFILES_DIR/scripts/soberano-bar-rs" ]; then
    ln -sfn "$DOTFILES_DIR/scripts/soberano-bar-rs" "$HOME/.local/bin/soberano-bar-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-bar-rs" "$HOME/.local/bin/soberano-bar" 2>/dev/null || true
fi

if [ -f "$DOTFILES_DIR/config/systemd/user/soberano-bar.service" ]; then
    mkdir -p "$CONFIG_DIR/systemd/user" 2>/dev/null || true
    _tmp_u="$(mktemp "$CONFIG_DIR/systemd/user/.soberano-bar.service.XXXXXX" 2>/dev/null || mktemp)"
    if sed "s|%h/dotfiles|${DOTFILES_DIR}|g" "$DOTFILES_DIR/config/systemd/user/soberano-bar.service" > "$_tmp_u" \
        && [ -s "$_tmp_u" ]; then
        chmod 0644 "$_tmp_u" 2>/dev/null || true
        # rename(2) atômico no mesmo diretório: nunca deixa a unit ausente se cair no meio.
        mv -f "$_tmp_u" "$CONFIG_DIR/systemd/user/soberano-bar.service" 2>/dev/null || rm -f "$_tmp_u"
    else
        rm -f "$_tmp_u"
    fi
fi

if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    systemctl --user disable --now wayle.service >/dev/null 2>&1 || true
    systemctl --user enable soberano-bar.service >/dev/null 2>&1 || true

    _gm=0
    _rt="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
    [ -f "$_rt/hypr_gamemode.state" ] && [ "$(cat "$_rt/hypr_gamemode.state" 2>/dev/null || echo 0)" = "1" ] && _gm=1
    [ -f /tmp/soberano_gamemode.state ] && [ "$(cat /tmp/soberano_gamemode.state 2>/dev/null || echo 0)" = "1" ] && _gm=1
    # Timers/atualizadores em segundo plano não herdam WAYLAND_DISPLAY; se há
    # sessão Hyprland do próprio usuário, o user manager do systemd consegue
    # iniciar a barra mesmo sem a variável no ambiente do updater.
    _session_up=0
    [ -n "${WAYLAND_DISPLAY:-}${HYPRLAND_INSTANCE_SIGNATURE:-}" ] && _session_up=1
    if [ "$_session_up" -eq 0 ] && command -v pgrep >/dev/null 2>&1 \
        && pgrep -u "$(id -u)" -x Hyprland >/dev/null 2>&1; then
        _session_up=1
    fi
    if [ "$_session_up" -eq 1 ] && [ "$_gm" -eq 0 ] && [ -x "$DOTFILES_DIR/scripts/soberano-bar-rs" ]; then
        systemctl --user reset-failed soberano-bar.service >/dev/null 2>&1 || true
        systemctl --user restart soberano-bar.service >/dev/null 2>&1 || true
    fi
fi

exit 0
