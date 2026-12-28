#!/usr/bin/env bash
# ==============================================================================
# Soberano Reproducible Local Benchmark Suite
# Measures live Private / PSS / SwapPss / TotalPss / RSS, CPU%, GPU FDs,
# binary sizes (all 28 Rust binaries + 1 shim), and Hyprland IPC latency.
#
# Usage:
#   ./bench/run.sh [--markdown]
# ==============================================================================
set -euo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_PATH")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
MARKDOWN=false
[[ "${1:-}" == "--markdown" ]] && MARKDOWN=true

CPU_MODEL=$(grep -m1 "model name" /proc/cpuinfo | cut -d: -f2 | xargs 2>/dev/null || echo "Unknown CPU")
KERNEL=$(uname -r)
DATE_STR=$(date "+%Y-%m-%d %H:%M")

# Find PID by exact executable basename via /proc/<pid>/cmdline (safe for names >15 chars)
find_pid() {
    local target="$1"
    local pdir base arg0
    for pdir in /proc/[0-9]*; do
        [ -r "$pdir/cmdline" ] || continue
        arg0=$(tr '\0' '\n' < "$pdir/cmdline" 2>/dev/null | head -n1 || true)
        base="${arg0##*/}"
        if [ "$base" = "$target" ]; then
            echo "${pdir#/proc/}"
            return 0
        fi
    done
    return 1
}

# Read Private / PSS / SwapPss / TotalPss / RSS from /proc/<pid>/smaps_rollup (in MB, raw floats separated by '|')
proc_mem_raw() {
    local pid="$1"
    if [ -r "/proc/$pid/smaps_rollup" ]; then
        awk '
            /^Rss:/           { rss = $2 }
            /^Pss:/           { pss = $2 }
            /^SwapPss:/       { swp = $2 }
            /^Private_Clean:/ { pc  = $2 }
            /^Private_Dirty:/ { pd  = $2 }
            END {
                printf "%.2f|%.2f|%.2f|%.2f|%.2f", (pc+pd)/1024, pss/1024, swp/1024, (pss+swp)/1024, rss/1024
            }
        ' "/proc/$pid/smaps_rollup"
    else
        local rss_kb
        rss_kb=$(ps -o rss= -p "$pid" 2>/dev/null | xargs || echo 0)
        awk -v r="$rss_kb" 'BEGIN { printf "0.00|0.00|0.00|0.00|%.2f", r/1024 }'
    fi
}

# Measure Hyprland command socket round-trip latency (20 iterations, median ms, pure Rust)
measure_ipc() {
    local bin="$DOTFILES_DIR/scripts/soberano-soundd-rs"
    if [ -x "$bin" ]; then
        "$bin" --bench-ipc 20 2>/dev/null || echo "N/A (sem sessão Hyprland)"
    else
        echo "N/A (soberano-soundd-rs ausente)"
    fi
}

# 6 base resident processes (included in resident total)
BASE_COMPONENTS=(
    "Hyprland"
    "soberano-bar-rs"
    "awww-daemon"
    "soberano-soundd-rs"
    "soberano-audiod"
    "soberano-polkitd"
)

# Optional / on-demand tools (0 MB when closed)
ONDEMAND_COMPONENTS=(
    "soberano-wallpaper-watcher-rs"
    "soberano-cockpit-bar-rs"
    "soberano-draft-ruler-rs"
    "soberano-theme-hud-rs"
    "soberano-overview-rs"
    "soberano-keybinds-rs"
    "soberano-hardware-menu-rs"
    "soberano-dashboard-rs"
    "soberano-sysup-rs"
    "soberano-launcher-rs"
    "soberano-shot-rs"
    "soberano-session-rs"
    "soberano-files-rs"
    "soberano-welcome-rs"
    "soberano-steam-rs"
)

BINARIES=(
    "libsoberano_lwe_mouse.so"
    "soberano-polkitd"
    "soberano-draft-ruler-rs"
    "soberano-sounds-gen-rs"
    "soberano-wallpaper-watcher-rs"
    "soberano-cockpit-bar-rs"
    "soberano-soundd-rs"
    "soberano-keybinds-rs"
    "soberano-session-rs"
    "soberano-power-rs"
    "soberano-welcome-rs"
    "soberano-cursors-gen-rs"
    "soberano-hardware-menu-rs"
    "soberano-polkit-rs"
    "soberano-theme-hud-rs"
    "display-picker-rs"
    "soberano-sysup-rs"
    "soberano-shot-rs"
    "soberano-launcher-rs"
    "soberano-overview-rs"
    "soberano-dashboard-rs"
    "soberano-files-rs"
    "wallpaper-picker-rs"
    "soberano-theme-rs"
    "soberano-bar-rs"
    "soberano-audiod"
    "soberano-audiod-rs"
    "soberano-steam-rs"
    "soberano-lock-rs"
)

IPC_RESULT=$(measure_ipc)

tot_priv="0.00"; tot_pss="0.00"; tot_swp="0.00"; tot_tpss="0.00"; tot_rss="0.00"; base_active=0

add_f() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f", a + b }'; }
fmt1()  { awk -v a="$1" 'BEGIN { printf "%.1f MB", a }'; }

if [ "$MARKDOWN" = true ]; then
    echo "### Benchmark Soberano ($DATE_STR)"
    echo ""
    echo "- **CPU:** $CPU_MODEL"
    echo "- **Kernel:** $KERNEL"
    echo "- **Hyprland IPC (\`.socket.sock\`):** $IPC_RESULT"
    echo ""
    echo "| Componente | Privado | PSS | SwapPss | TotalPss | RSS | CPU |"
    echo "| :--- | ---: | ---: | ---: | ---: | ---: | ---: |"
    for label in "${BASE_COMPONENTS[@]}"; do
        pid=$(find_pid "$label" || true)
        if [ -n "$pid" ]; then
            IFS='|' read -r priv pss swp tpss rss <<<"$(proc_mem_raw "$pid")"
            cpu=$(ps -o %cpu= -p "$pid" 2>/dev/null | xargs || echo "0.0")
            tot_priv=$(add_f "$tot_priv" "$priv")
            tot_pss=$(add_f "$tot_pss" "$pss")
            tot_swp=$(add_f "$tot_swp" "$swp")
            tot_tpss=$(add_f "$tot_tpss" "$tpss")
            tot_rss=$(add_f "$tot_rss" "$rss")
            base_active=$((base_active + 1))
            echo "| \`$label\` | $(fmt1 "$priv") | $(fmt1 "$pss") | $(fmt1 "$swp") | **$(fmt1 "$tpss")** | $(fmt1 "$rss") | ${cpu}% |"
        else
            echo "| \`$label\` | *(inativo)* | - | - | - | - | - |"
        fi
    done
    echo "| **Total base residente ($base_active/6 procs)** | **$(fmt1 "$tot_priv")** | **$(fmt1 "$tot_pss")** | **$(fmt1 "$tot_swp")** | **$(fmt1 "$tot_tpss")** | **$(fmt1 "$tot_rss")** | - |"
    for label in "${ONDEMAND_COMPONENTS[@]}"; do
        pid=$(find_pid "$label" || true)
        if [ -n "$pid" ]; then
            IFS='|' read -r priv pss swp tpss rss <<<"$(proc_mem_raw "$pid")"
            cpu=$(ps -o %cpu= -p "$pid" 2>/dev/null | xargs || echo "0.0")
            echo "| \`$label\` *(sob demanda)* | $(fmt1 "$priv") | $(fmt1 "$pss") | $(fmt1 "$swp") | $(fmt1 "$tpss") | $(fmt1 "$rss") | ${cpu}% |"
        else
            echo "| \`$label\` | *(inativo · 0 MB)* | - | - | - | - | - |"
        fi
    done
    echo ""
    echo "| Artefato nativo (Rust) | Tamanho |"
    echo "| :--- | ---: |"
    for b in "${BINARIES[@]}"; do
        p="$DOTFILES_DIR/scripts/$b"
        if [ -f "$p" ]; then
            sz=$(du -h "$p" | cut -f1)
            echo "| \`$b\` | $sz |"
        fi
    done
else
    printf "\n=== Soberano Benchmark (%s) ===\n" "$DATE_STR"
    printf "CPU:    %s\n" "$CPU_MODEL"
    printf "Kernel: %s\n" "$KERNEL"
    printf "IPC:    %s\n\n" "$IPC_RESULT"

    printf "%-30s %-10s %-10s %-10s %-10s %-10s %-6s\n" "COMPONENTE" "PRIVADO" "PSS" "SWAPPSS" "TOTALPSS" "RSS" "CPU"
    printf "%-30s %-10s %-10s %-10s %-10s %-10s %-6s\n" "------------------------------" "----------" "----------" "----------" "----------" "----------" "------"
    for label in "${BASE_COMPONENTS[@]}"; do
        pid=$(find_pid "$label" || true)
        if [ -n "$pid" ]; then
            IFS='|' read -r priv pss swp tpss rss <<<"$(proc_mem_raw "$pid")"
            cpu=$(ps -o %cpu= -p "$pid" 2>/dev/null | xargs || echo "0.0")
            tot_priv=$(add_f "$tot_priv" "$priv")
            tot_pss=$(add_f "$tot_pss" "$pss")
            tot_swp=$(add_f "$tot_swp" "$swp")
            tot_tpss=$(add_f "$tot_tpss" "$tpss")
            tot_rss=$(add_f "$tot_rss" "$rss")
            base_active=$((base_active + 1))
            printf "%-30s %-10s %-10s %-10s %-10s %-10s %s%%\n" "$label" "$(fmt1 "$priv")" "$(fmt1 "$pss")" "$(fmt1 "$swp")" "$(fmt1 "$tpss")" "$(fmt1 "$rss")" "$cpu"
        else
            printf "%-30s %-10s %-10s %-10s %-10s %-10s %s\n" "$label" "(inativo)" "-" "-" "-" "-" "-"
        fi
    done
    printf "%-30s %-10s %-10s %-10s %-10s %-10s %s\n" "------------------------------" "----------" "----------" "----------" "----------" "----------" "------"
    printf "%-30s %-10s %-10s %-10s %-10s %-10s %s\n" "TOTAL BASE ($base_active/6 procs)" "$(fmt1 "$tot_priv")" "$(fmt1 "$tot_pss")" "$(fmt1 "$tot_swp")" "$(fmt1 "$tot_tpss")" "$(fmt1 "$tot_rss")" "-"
    printf "\n"
    for label in "${ONDEMAND_COMPONENTS[@]}"; do
        pid=$(find_pid "$label" || true)
        if [ -n "$pid" ]; then
            IFS='|' read -r priv pss swp tpss rss <<<"$(proc_mem_raw "$pid")"
            cpu=$(ps -o %cpu= -p "$pid" 2>/dev/null | xargs || echo "0.0")
            printf "%-30s %-10s %-10s %-10s %-10s %-10s %s%%\n" "$label" "$(fmt1 "$priv")" "$(fmt1 "$pss")" "$(fmt1 "$swp")" "$(fmt1 "$tpss")" "$(fmt1 "$rss")" "$cpu"
        else
            printf "%-30s %-10s %-10s %-10s %-10s %-10s %s\n" "$label" "(inativo)" "-" "-" "-" "-" "-"
        fi
    done

    printf "\n%-32s %s\n" "ARTEFATO RUST (28 BINS + 1 SHIM)" "TAMANHO"
    printf "%-32s %s\n" "--------------------------------" "-------"
    for b in "${BINARIES[@]}"; do
        p="$DOTFILES_DIR/scripts/$b"
        if [ -f "$p" ]; then
            printf "%-32s %s\n" "$b" "$(du -h "$p" | cut -f1)"
        fi
    done
    printf "\nDica: rode './bench/run.sh --markdown' para gerar a tabela pronta para o README.\n\n"
fi
