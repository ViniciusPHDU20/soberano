#!/usr/bin/env bash
# ==============================================================================
# Soberano Boot Chime — Compat Shim for `soberano-soundd-rs --boot`
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
BIN="$SCRIPT_DIR/soberano-soundd-rs"

if [ -x "$BIN" ]; then
    exec "$BIN" --boot
fi
exit 0
