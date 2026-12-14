#!/usr/bin/env bash
# ==============================================================================
# Soberano Procedural Sound Pack Generator — Thin wrapper for soberano-sounds-gen-rs
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN="$SCRIPT_DIR/soberano-sounds-gen-rs"

if [ ! -x "$BIN" ] && [ -x "$DOTFILES_DIR/tools/build.sh" ]; then
    bash "$DOTFILES_DIR/tools/build.sh" --no-sudo --only soberano-sounds-gen-rs >/dev/null 2>&1 || true
fi

if [ -x "$BIN" ]; then
    exec "$BIN" "$@"
fi

echo "Erro: binário soberano-sounds-gen-rs ausente. Execute: bash ~/dotfiles/tools/build.sh --only soberano-sounds-gen-rs" >&2
exit 1
