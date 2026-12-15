#!/usr/bin/env bash
# ==============================================================================
# Soberano // Force Kill Active Window & Process — Shim for soberano-power-rs
# Bound to: Super + Shift + Q
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN="$SCRIPT_DIR/soberano-power-rs"

if [ ! -x "$BIN" ] && [ -x "$DOTFILES_DIR/tools/build.sh" ]; then
    bash "$DOTFILES_DIR/tools/build.sh" --no-sudo --only soberano-power-rs >/dev/null 2>&1 || true
fi

if [ -x "$BIN" ]; then
    exec "$BIN" --kill-active "$@"
fi

echo "Erro: binário nativo $BIN ausente. Rode: bash $DOTFILES_DIR/tools/build.sh --only soberano-power-rs" >&2
exit 1
