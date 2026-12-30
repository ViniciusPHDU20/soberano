#!/usr/bin/env bash
# ==============================================================================
# Soberano Reproducible Local Benchmark Suite
# Live session snapshot measuring Private / PSS / SwapPss / TotalPss / RSS,
# CPU%, GPU FDs, binary sizes (all 31 Rust binaries + 1 shim), and Hyprland IPC latency.
# Note: sums all active PIDs per component and displays N/A when smaps_rollup is unreadable.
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
COMPOSITOR=$(Hyprland --version 2>/dev/null | head -n1 | xargs || echo "N/A")
SWAP_INFO=$(awk '/^SwapTotal:/ {t=$2} /^SwapFree:/ {f=$2} END { if (t>0) printf "%.0f/%.0f MB usados", (t-f)/1024, t/1024; else print "0 MB (desativado)" }' /proc/meminfo 2>/dev/null || echo "N/A")

# Find all PIDs matching exact executable basename via /proc/<pid>/cmdline (safe for names >15 chars)
find_pids() {
    local target="$1"
    local pdir base arg0 found=1
    for pdir in /proc/[0-9]*; do
        [ -r "$pdir/cmdline" ] || continue
        arg0=$(tr '\0' '\n' < "$pdir/cmdline" 2>/dev/null | head -n1 || true)
        base="${arg0##*/}"
        if [ "$base" = "$target" ]; then
            echo "${pdir#/proc/}"
            found=0
        fi
    done
    return "$found"
}

# Read summed Private / PSS / SwapPss / TotalPss / RSS across one or more PIDs.
# Outputs "N/A" (never 0.00) for smaps fields when /proc/<pid>/smaps_rollup is unreadable.
proc_mem_sum() {
    local pids=("$@")
    local smaps_ok=1
    local t_priv="0.00" t_pss="0.00" t_swp="0.00" t_tpss="0.00" t_rss="0.00"
    local pid priv pss swp tpss rss rss_kb
    for pid in "${pids[@]}"; do
        if [ -r "/proc/$pid/smaps_rollup" ]; then
            IFS='|' read -r priv pss swp tpss rss <<<"$(awk '
                /^Rss:/           { rss = $2 }
                /^Pss:/           { pss = $2 }
                /^SwapPss:/       { swp = $2 }
                /^Private_Clean:/ { pc  = $2 }
                /^Private_Dirty:/ { pd  = $2 }
                END {
                    printf "%.2f|%.2f|%.2f|%.2f|%.2f", (pc+pd)/1024, pss/1024, swp/1024, (pss+swp)/1024, rss/1024
                }
            ' "/proc/$pid/smaps_rollup")"
            t_priv=$(awk -v a="$t_priv" -v b="$priv" 'BEGIN { printf "%.2f", a+b }')
            t_pss=$(awk -v a="$t_pss" -v b="$pss" 'BEGIN { printf "%.2f", a+b }')
            t_swp=$(awk -v a="$t_swp" -v b="$swp" 'BEGIN { printf "%.2f", a+b }')
            t_tpss=$(awk -v a="$t_tpss" -v b="$tpss" 'BEGIN { printf "%.2f", a+b }')
            t_rss=$(awk -v a="$t_rss" -v b="$rss" 'BEGIN { printf "%.2f", a+b }')
        else
            smaps_ok=0
            rss_kb=$(ps -o rss= -p "$pid" 2>/dev/null | xargs || echo 0)
            t_rss=$(awk -v a="$t_rss" -v r="$rss_kb" 'BEGIN { printf "%.2f", a + r/1024 }')
        fi
    done
    if [ "$smaps_ok" -eq 1 ]; then
        printf '%s|%s|%s|%s|%s' "$t_priv" "$t_pss" "$t_swp" "$t_tpss" "$t_rss"
    else
        printf 'N/A|N/A|N/A|N/A|%s' "$t_rss"
    fi
}

proc_cpu_sum() {
    local pid_csv
    pid_csv=$(IFS=,; echo "$*")
    ps -o %cpu= -p "$pid_csv" 2>/dev/null | awk '{ s += $1 } END { printf "%.1f", s + 0 }'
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
    "soberano-bigpicture-rs"
    "soberano-steam-rs"
    "soberano-eac-sandbox"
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
    "soberano-bigpicture-rs"
    "soberano-steam-rs"
    "soberano-eac-sandbox"
    "soberano-eac-helper"
    "soberano-lock-rs"
)

IPC_RESULT=$(measure_ipc)

tot_priv="0.00"; tot_pss="0.00"; tot_swp="0.00"; tot_tpss="0.00"; tot_rss="0.00"; base_active=0; any_smaps_na=0

add_f() {
    if [ "$1" = "N/A" ] || [ "$2" = "N/A" ]; then
        echo "N/A"
    else
        awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f", a + b }'
    fi
}
fmt1() {
    if [ "$1" = "N/A" ]; then
        echo "N/A"
    else
        awk -v a="$1" 'BEGIN { printf "%.1f MB", a }'
    fi
}

if [ "$MARKDOWN" = true ]; then
    echo "### Benchmark Soberano — Snapshot da Sessão Ativa ($DATE_STR)"
    echo ""
    echo "- **CPU:** $CPU_MODEL"
    echo "- **Kernel:** $KERNEL"
    echo "- **Compositor:** $COMPOSITOR"
    echo "- **Swap:** $SWAP_INFO"
    echo "- **Hyprland IPC (\`.socket.sock\`):** $IPC_RESULT"
    echo ""
    echo "| Componente | Privado | PSS | SwapPss | TotalPss | RSS | CPU |"
    echo "| :--- | ---: | ---: | ---: | ---: | ---: | ---: |"
    for label in "${BASE_COMPONENTS[@]}"; do
        mapfile -t pids < <(find_pids "$label" || true)
        if [ "${#pids[@]}" -gt 0 ]; then
            IFS='|' read -r priv pss swp tpss rss <<<"$(proc_mem_sum "${pids[@]}")"
            cpu=$(proc_cpu_sum "${pids[@]}")
            [ "$pss" = "N/A" ] && any_smaps_na=1
            tot_priv=$(add_f "$tot_priv" "$priv")
            tot_pss=$(add_f "$tot_pss" "$pss")
            tot_swp=$(add_f "$tot_swp" "$swp")
            tot_tpss=$(add_f "$tot_tpss" "$tpss")
            tot_rss=$(add_f "$tot_rss" "$rss")
            base_active=$((base_active + 1))
            tag="$label"
            [ "${#pids[@]}" -gt 1 ] && tag="$label (${#pids[@]}×)"
            echo "| \`$tag\` | $(fmt1 "$priv") | $(fmt1 "$pss") | $(fmt1 "$swp") | **$(fmt1 "$tpss")** | $(fmt1 "$rss") | ${cpu}% |"
        else
            echo "| \`$label\` | *(inativo)* | - | - | - | - | - |"
        fi
    done
    echo "| **Total base residente ($base_active/6 procs)** | **$(fmt1 "$tot_priv")** | **$(fmt1 "$tot_pss")** | **$(fmt1 "$tot_swp")** | **$(fmt1 "$tot_tpss")** | **$(fmt1 "$tot_rss")** | - |"
    for label in "${ONDEMAND_COMPONENTS[@]}"; do
        mapfile -t pids < <(find_pids "$label" || true)
        if [ "${#pids[@]}" -gt 0 ]; then
            IFS='|' read -r priv pss swp tpss rss <<<"$(proc_mem_sum "${pids[@]}")"
            cpu=$(proc_cpu_sum "${pids[@]}")
            echo "| \`$label\` *(sob demanda)* | $(fmt1 "$priv") | $(fmt1 "$pss") | $(fmt1 "$swp") | $(fmt1 "$tpss") | $(fmt1 "$rss") | ${cpu}% |"
        else
            echo "| \`$label\` | *(inativo · 0 MB)* | - | - | - | - | - |"
        fi
    done
    [ "$any_smaps_na" -eq 1 ] && echo "" && echo "> *Nota:* \`N/A\` indica que \`/proc/<pid>/smaps_rollup\` não pôde ser lido sem permissão elevada; apenas RSS foi somado."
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
    printf "\n=== Soberano Benchmark — Snapshot da Sessão Ativa (%s) ===\n" "$DATE_STR"
    printf "CPU:        %s\n" "$CPU_MODEL"
    printf "Kernel:     %s\n" "$KERNEL"
    printf "Compositor: %s\n" "$COMPOSITOR"
    printf "Swap:       %s\n" "$SWAP_INFO"
    printf "IPC:        %s\n\n" "$IPC_RESULT"

    printf "%-30s %-10s %-10s %-10s %-10s %-10s %-6s\n" "COMPONENTE" "PRIVADO" "PSS" "SWAPPSS" "TOTALPSS" "RSS" "CPU"
    printf "%-30s %-10s %-10s %-10s %-10s %-10s %-6s\n" "------------------------------" "----------" "----------" "----------" "----------" "----------" "------"
    for label in "${BASE_COMPONENTS[@]}"; do
        mapfile -t pids < <(find_pids "$label" || true)
        if [ "${#pids[@]}" -gt 0 ]; then
            IFS='|' read -r priv pss swp tpss rss <<<"$(proc_mem_sum "${pids[@]}")"
            cpu=$(proc_cpu_sum "${pids[@]}")
            [ "$pss" = "N/A" ] && any_smaps_na=1
            tot_priv=$(add_f "$tot_priv" "$priv")
            tot_pss=$(add_f "$tot_pss" "$pss")
            tot_swp=$(add_f "$tot_swp" "$swp")
            tot_tpss=$(add_f "$tot_tpss" "$tpss")
            tot_rss=$(add_f "$tot_rss" "$rss")
            base_active=$((base_active + 1))
            tag="$label"
            [ "${#pids[@]}" -gt 1 ] && tag="$label (${#pids[@]}x)"
            printf "%-30s %-10s %-10s %-10s %-10s %-10s %s%%\n" "$tag" "$(fmt1 "$priv")" "$(fmt1 "$pss")" "$(fmt1 "$swp")" "$(fmt1 "$tpss")" "$(fmt1 "$rss")" "$cpu"
        else
            printf "%-30s %-10s %-10s %-10s %-10s %-10s %s\n" "$label" "(inativo)" "-" "-" "-" "-" "-"
        fi
    done
    printf "%-30s %-10s %-10s %-10s %-10s %-10s %s\n" "------------------------------" "----------" "----------" "----------" "----------" "----------" "------"
    printf "%-30s %-10s %-10s %-10s %-10s %-10s %s\n" "TOTAL BASE ($base_active/6 procs)" "$(fmt1 "$tot_priv")" "$(fmt1 "$tot_pss")" "$(fmt1 "$tot_swp")" "$(fmt1 "$tot_tpss")" "$(fmt1 "$tot_rss")" "-"
    printf "\n"
    for label in "${ONDEMAND_COMPONENTS[@]}"; do
        mapfile -t pids < <(find_pids "$label" || true)
        if [ "${#pids[@]}" -gt 0 ]; then
            IFS='|' read -r priv pss swp tpss rss <<<"$(proc_mem_sum "${pids[@]}")"
            cpu=$(proc_cpu_sum "${pids[@]}")
            printf "%-30s %-10s %-10s %-10s %-10s %-10s %s%%\n" "$label" "$(fmt1 "$priv")" "$(fmt1 "$pss")" "$(fmt1 "$swp")" "$(fmt1 "$tpss")" "$(fmt1 "$rss")" "$cpu"
        else
            printf "%-30s %-10s %-10s %-10s %-10s %-10s %s\n" "$label" "(inativo)" "-" "-" "-" "-" "-"
        fi
    done

    printf "\n%-32s %s\n" "ARTEFATO RUST (31 BINS + 1 SHIM)" "TAMANHO"
    printf "%-32s %s\n" "--------------------------------" "-------"
    for b in "${BINARIES[@]}"; do
        p="$DOTFILES_DIR/scripts/$b"
        if [ -f "$p" ]; then
            printf "%-32s %s\n" "$b" "$(du -h "$p" | cut -f1)"
        fi
    done
    printf "\nDica: rode './bench/run.sh --markdown' para gerar a tabela pronta para o README.\n\n"
fi
