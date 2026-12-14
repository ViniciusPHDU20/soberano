#!/usr/bin/env bash
# ==============================================================================
# Soberano Live Wallpaper Engine — Thin wrapper delegating to wallpaper-picker-rs
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN="$SCRIPT_DIR/wallpaper-picker-rs"

if [ ! -x "$BIN" ] && [ -x "$DOTFILES_DIR/tools/build.sh" ]; then
    bash "$DOTFILES_DIR/tools/build.sh" --no-sudo --only wallpaper-picker-rs >/dev/null 2>&1 || true
fi

if [ ! -x "$BIN" ]; then
    echo "Erro: binário wallpaper-picker-rs ausente. Execute: bash ~/dotfiles/tools/build.sh --only wallpaper-picker-rs" >&2
    exit 1
fi

case "${1:-}" in
    --launch-wa-studio) exec "$BIN" --launch-wa-studio ;;
    --stop)             exec "$BIN" --live-stop ;;
    --reload)           exec "$BIN" --live-reload ;;
    --volume)           exec "$BIN" --live-volume "${2:-50}" ;;
    --mute)             exec "$BIN" --live-mute "${2:-1}" ;;
    --runtime-mute)     exec "$BIN" --live-runtime-mute "${2:-1}" ;;
    --status)           exec "$BIN" --live-status ;;
    --toggle)           exec "$BIN" --live-toggle ;;
    -h|--help)          exec "$BIN" --help ;;
    -V|--version)       exec "$BIN" --version ;;
    "")                 exec "$BIN" --live-menu ;;
    *)                  exec "$BIN" --live "$1" ;;
esac
