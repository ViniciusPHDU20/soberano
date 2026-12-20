#!/usr/bin/env bash
# Runs the #[ignore] PipeWire integration tests inside a private, throwaway PipeWire +
# WirePlumber + pipewire-pulse session (own XDG_RUNTIME_DIR under /tmp). Never touches the
# operator's live PipeWire session.
set -euo pipefail

CRATE_DIR="$(cd "$(dirname "$0")/.." && pwd)"
RUN_DIR="${TMPDIR:-/tmp}/soberano-audiod-pw-$$"
mkdir -p "$RUN_DIR/run"
chmod 700 "$RUN_DIR/run"

export XDG_RUNTIME_DIR="$RUN_DIR/run"
unset PIPEWIRE_REMOTE PIPEWIRE_RUNTIME_DIR

PW_PID="" WP_PID="" PP_PID=""
cleanup() {
    [ -n "$PP_PID" ] && kill "$PP_PID" 2>/dev/null || true
    [ -n "$WP_PID" ] && kill "$WP_PID" 2>/dev/null || true
    [ -n "$PW_PID" ] && kill "$PW_PID" 2>/dev/null || true
    wait 2>/dev/null || true
    rm -rf "$RUN_DIR"
}
trap cleanup EXIT

pipewire >"$RUN_DIR/pipewire.log" 2>&1 &
PW_PID=$!
for _ in $(seq 1 50); do
    [ -S "$XDG_RUNTIME_DIR/pipewire-0" ] && break
    sleep 0.1
done
if [ ! -S "$XDG_RUNTIME_DIR/pipewire-0" ]; then
    echo "pipewire did not start; log:" >&2
    cat "$RUN_DIR/pipewire.log" >&2
    exit 1
fi

wireplumber >"$RUN_DIR/wireplumber.log" 2>&1 &
WP_PID=$!
sleep 1.5

pipewire-pulse >"$RUN_DIR/pulse.log" 2>&1 &
PP_PID=$!
sleep 1

# A stable non-channel sink stands in for the physical output device. (WirePlumber's
# auto_null fallback can disappear when the first sink appears, so don't rely on it.)
pactl load-module module-null-sink sink_name=test.hw.sink sink_properties=device.description="TestHW" >/dev/null 2>&1 || true
sleep 0.8

cd "$CRATE_DIR"
cargo test --test pipewire_integration -- --ignored --nocapture --test-threads=1 "$@"
