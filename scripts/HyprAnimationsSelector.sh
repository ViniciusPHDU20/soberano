#!/usr/bin/env bash
# ==============================================================================
# Soberano Hyprland Animations Selector — Compat Shim for `soberano-theme-rs`
# Bound to: Super + Alt + A
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN="$SCRIPT_DIR/soberano-theme-rs"

if [ ! -x "$BIN" ] && [ -x "$DOTFILES_DIR/tools/build.sh" ]; then
    bash "$DOTFILES_DIR/tools/build.sh" --no-sudo --only soberano-theme-rs >/dev/null 2>&1 || true
fi

if [ -x "$BIN" ]; then
    exec "$BIN" animations "$@"
fi

echo "Erro: binário nativo $BIN ausente. Rode: bash $DOTFILES_DIR/tools/build.sh --only soberano-theme-rs" >&2
exit 1
