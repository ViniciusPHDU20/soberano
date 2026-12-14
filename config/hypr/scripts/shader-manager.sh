#!/usr/bin/env bash
# ==============================================================================
# Hyprland Post-Processing GLSL Shader Manager
# Thin wrapper delegating to native soberano-theme-rs shader engine
# ==============================================================================
set -euo pipefail

DOTFILES_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/../../.." && pwd)"
BIN="$DOTFILES_DIR/scripts/soberano-theme-rs"

if [ ! -x "$BIN" ] && [ -x "$DOTFILES_DIR/tools/build.sh" ]; then
    bash "$DOTFILES_DIR/tools/build.sh" --no-sudo --only soberano-theme-rs >/dev/null 2>&1 || true
fi

if [ -x "$BIN" ]; then
    exec "$BIN" shader "${1:-menu}"
fi

echo "Erro: binário soberano-theme-rs ausente. Execute: bash ~/dotfiles/tools/build.sh --only soberano-theme-rs" >&2
exit 1
