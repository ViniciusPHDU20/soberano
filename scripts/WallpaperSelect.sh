#!/usr/bin/env bash
# ==============================================================================
# Soberano Wallpaper & Matugen Engine (Super + W / Super + Alt + W)
# Thin wrapper delegating all GUI & CLI actions to native wallpaper-picker-rs
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN="$SCRIPT_DIR/wallpaper-picker-rs"

if [ ! -x "$BIN" ] && [ -x "$DOTFILES_DIR/tools/build.sh" ]; then
    bash "$DOTFILES_DIR/tools/build.sh" --no-sudo --only wallpaper-picker-rs >/dev/null 2>&1 || true
fi

if [ -x "$BIN" ]; then
    exec "$BIN" "$@"
fi

echo "Erro: binário wallpaper-picker-rs ausente. Execute: bash ~/dotfiles/tools/build.sh --only wallpaper-picker-rs" >&2
exit 1
