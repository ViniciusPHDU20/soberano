#!/usr/bin/env bash
# ==============================================================================
# Soberano ScreenShot Engine — thin wrapper over native soberano-shot-rs
# ==============================================================================
set -euo pipefail

DOTFILES_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)"
BIN="$DOTFILES_DIR/scripts/soberano-shot-rs"

if [ ! -x "$BIN" ] && [ -x "$DOTFILES_DIR/tools/build.sh" ]; then
    bash "$DOTFILES_DIR/tools/build.sh" --no-sudo --only soberano-shot-rs >/dev/null 2>&1 || true
fi

if [ -x "$BIN" ]; then
    exec "$BIN" "${@:---area}"
fi

echo "Erro: binário soberano-shot-rs ausente. Execute: bash ~/dotfiles/tools/build.sh --only soberano-shot-rs" >&2
exit 1
