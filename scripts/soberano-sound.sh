#!/usr/bin/env bash
# ==============================================================================
# Soberano Theme Sound Player — Compat Shim for `soberano-soundd-rs`
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
BIN="$SCRIPT_DIR/soberano-soundd-rs"

[ -n "${1:-}" ] || exit 0
if [ -x "$BIN" ]; then
    exec "$BIN" --play "$1"
fi
exit 0
