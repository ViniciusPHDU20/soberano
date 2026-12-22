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
    _tmp_u="$(mktemp)"
    sed "s|%h/dotfiles|${DOTFILES_DIR}|g" "$DOTFILES_DIR/config/systemd/user/soberano-bar.service" > "$_tmp_u"
    rm -f "$CONFIG_DIR/systemd/user/soberano-bar.service"
    mv -f "$_tmp_u" "$CONFIG_DIR/systemd/user/soberano-bar.service" 2>/dev/null || rm -f "$_tmp_u"
fi

if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    systemctl --user disable --now wayle.service >/dev/null 2>&1 || true
    systemctl --user enable soberano-bar.service >/dev/null 2>&1 || true

    _gm=0
    _rt="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
    [ -f "$_rt/hypr_gamemode.state" ] && [ "$(cat "$_rt/hypr_gamemode.state" 2>/dev/null || echo 0)" = "1" ] && _gm=1
    [ -f /tmp/soberano_gamemode.state ] && [ "$(cat /tmp/soberano_gamemode.state 2>/dev/null || echo 0)" = "1" ] && _gm=1
    if [ -n "${WAYLAND_DISPLAY:-}" ] && [ "$_gm" -eq 0 ] && [ -x "$DOTFILES_DIR/scripts/soberano-bar-rs" ]; then
        systemctl --user reset-failed soberano-bar.service >/dev/null 2>&1 || true
        systemctl --user restart soberano-bar.service >/dev/null 2>&1 || true
    fi
fi

exit 0
