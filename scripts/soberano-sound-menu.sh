#!/usr/bin/env bash
# ==============================================================================
# Soberano Sound Menu (Fuzzel) — Compat Shim for `soberano-soundd-rs --menu`
# Bound to: Super + Alt + M
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN="$SCRIPT_DIR/soberano-soundd-rs"

if [ ! -x "$BIN" ] && [ -x "$DOTFILES_DIR/tools/build.sh" ]; then
    bash "$DOTFILES_DIR/tools/build.sh" --no-sudo --only soberano-soundd-rs >/dev/null 2>&1 || true
fi

if [ -x "$BIN" ]; then
    exec "$BIN" --menu "$@"
fi

echo "Erro: binário nativo $BIN ausente. Rode: bash $DOTFILES_DIR/tools/build.sh --only soberano-soundd-rs" >&2
exit 1
