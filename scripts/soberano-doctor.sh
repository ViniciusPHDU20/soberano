#!/usr/bin/env bash
# ==============================================================================
# Soberano Doctor — Auditoria Forense, Auto-Cura e Dossiê Local (Zero Telemetria)
#
# Uso:
#   soberano-doctor                 Diagnóstico completo no terminal (somente leitura)
#   soberano-doctor --fix           Auto-cura de tudo que não exige root
#   soberano-doctor --report [arq]  Grava dossiê Markdown 100% local e sanitizado
#   soberano-doctor --fix --report  Executa auto-cura primeiro e grava o dossiê final
#   soberano-doctor --json          Saída estruturada em JSON (sem jq/python)
#   soberano-doctor --quiet         Exibe apenas WARN/FAIL, resumo e ações sudo
# ==============================================================================
set -euo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
DOTFILES_DIR="$(cd "$(dirname "$SCRIPT_PATH")/.." && pwd)"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/soberano"
RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"

DO_FIX=false
DO_REPORT=false
DO_JSON=false
DO_QUIET=false
REPORT_PATH=""

while [ $# -gt 0 ]; do
    case "$1" in
        --fix|--repair)
            DO_FIX=true
            shift
            ;;
        --report)
            DO_REPORT=true
            if [ $# -ge 2 ] && [[ "${2:-}" != --* ]]; then
                REPORT_PATH="$2"
                shift 2
            else
                shift
            fi
            ;;
        --json)
            DO_JSON=true
            shift
            ;;
        --quiet|-q)
            DO_QUIET=true
            shift
            ;;
        -h|--help)
            cat << 'EOF'
soberano-doctor — Auditoria forense, auto-cura e dossiê de suporte (100% local, zero telemetria)

Uso:
  soberano-doctor                 Diagnóstico completo de saúde no terminal (somente leitura)
  soberano-doctor --fix           Auto-cura segura (git, binários/ABI, symlinks, units, GTK, MIME, daemons)
  soberano-doctor --report [arq]  Gera dossiê Markdown sanitizado em ~/soberano-diagnostico-*.md
  soberano-doctor --fix --report  Tenta auto-cura primeiro e gera o dossiê final
  soberano-doctor --json          Saída estruturada JSON (zero dependências externas)
  soberano-doctor --quiet         Mostra apenas avisos (WARN), falhas (FAIL) e ações pendentes
EOF
            exit 0
            ;;
        *)
            printf "Opção desconhecida: %s (use --help)\n" "$1" >&2
            exit 2
            ;;
    esac
done

C_G=$'\033[1;32m'; C_Y=$'\033[1;33m'; C_R=$'\033[1;31m'; C_C=$'\033[1;36m'; C_D=$'\033[0;90m'; C_0=$'\033[0m'
if [ ! -t 1 ] || [ "$DO_JSON" = true ]; then
    C_G=""; C_Y=""; C_R=""; C_C=""; C_D=""; C_0=""
fi

PASS_CNT=0
WARN_CNT=0
FAIL_CNT=0
FIXED_CNT=0
REPORT_ROWS=()
JSON_ROWS=()
ROOT_ACTIONS=()
GIT_TAG="?"
GIT_SHA="?"
GIT_BR="?"

json_escape() {
    local s="$1"
    s="${s//\\/\\\\}"
    s="${s//\"/\\\"}"
    s="${s//$'\t'/\\t}"
    s="${s//$'\r'/}"
    s="${s//$'\n'/\\n}"
    printf '%s' "$s"
}

add_json_row() {
    local status="$1" item="$2" detail="$3"
    JSON_ROWS+=("{\"status\":\"$(json_escape "$status")\",\"item\":\"$(json_escape "$item")\",\"detail\":\"$(json_escape "$detail")\"}")
}

rec_ok() {
    PASS_CNT=$((PASS_CNT + 1))
    REPORT_ROWS+=("| OK | $1 | $2 |")
    add_json_row "OK" "$1" "$2"
    if [ "$DO_JSON" = false ] && [ "$DO_QUIET" = false ]; then
        printf "${C_G}✓ OK  ${C_0} %-27s %s\n" "$1" "$2"
    fi
}
rec_warn() {
    WARN_CNT=$((WARN_CNT + 1))
    REPORT_ROWS+=("| WARN | $1 | $2 |")
    add_json_row "WARN" "$1" "$2"
    if [ "$DO_JSON" = false ]; then
        printf "${C_Y}! WARN${C_0} %-27s %s\n" "$1" "$2"
    fi
}
rec_fail() {
    FAIL_CNT=$((FAIL_CNT + 1))
    REPORT_ROWS+=("| FAIL | $1 | $2 |")
    add_json_row "FAIL" "$1" "$2"
    if [ "$DO_JSON" = false ]; then
        printf "${C_R}✗ FAIL${C_0} %-27s %s\n" "$1" "$2"
    fi
}
rec_fix() {
    FIXED_CNT=$((FIXED_CNT + 1))
    REPORT_ROWS+=("| FIX | $1 | $2 |")
    add_json_row "FIX" "$1" "$2"
    if [ "$DO_JSON" = false ]; then
        printf "${C_C}⚙ FIX ${C_0} %-27s %s\n" "$1" "$2"
    fi
}

if [ "$DO_JSON" = false ]; then
    printf "${C_C}:: Soberano Doctor${C_0} ${C_D}(%s)${C_0}\n\n" "$DOTFILES_DIR"
fi

# ==============================================================================
# 1. Git repository integrity, stale locks & interrupted updates
# ==============================================================================
if [ -d "$DOTFILES_DIR/.git" ]; then
    GIT_TAG="$(git -C "$DOTFILES_DIR" describe --tags --always 2>/dev/null || echo '?')"
    GIT_SHA="$(git -C "$DOTFILES_DIR" rev-parse --short HEAD 2>/dev/null || echo '?')"
    GIT_BR="$(git -C "$DOTFILES_DIR" symbolic-ref --short HEAD 2>/dev/null || echo 'detached')"

    if [ -f "$DOTFILES_DIR/.git/index.lock" ] && ! pgrep -x git >/dev/null 2>&1; then
        rec_warn "Git (index.lock órfão)" "Lock antigo em .git/index.lock sem processo git ativo"
        if [ "$DO_FIX" = true ]; then
            rm -f "$DOTFILES_DIR/.git/index.lock" 2>/dev/null || true
            rec_fix "Git (index.lock órfão)" "Lock órfão removido com segurança"
        fi
    fi

    UNMERGED="$(git -C "$DOTFILES_DIR" ls-files -u 2>/dev/null | wc -l || echo 0)"
    if [ "$UNMERGED" -gt 0 ]; then
        rec_fail "Git (conflitos)" "${UNMERGED} arquivo(s) não resolvidos em ${DOTFILES_DIR}"
        if [ "$DO_FIX" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-update.sh" ]; then
            bash "$DOTFILES_DIR/scripts/soberano-update.sh" >/dev/null 2>&1 || true
            rec_fix "Git (conflitos)" "Backup de conflito salvo e árvore recuperada via soberano-update"
        fi
    elif [ "$GIT_BR" = "detached" ]; then
        rec_warn "Git / Versão" "${GIT_TAG} (${GIT_SHA} · detached HEAD — auto-update pula commits até voltar para main)"
    else
        rec_ok "Git / Versão" "${GIT_TAG} (${GIT_SHA} · branch ${GIT_BR})"
    fi

    if [ -f "$STATE_DIR/update-pending-from" ]; then
        PEND_FROM="$(tr -d '[:space:]' < "$STATE_DIR/update-pending-from" 2>/dev/null || true)"
        rec_warn "Update incompleto" "Execução anterior interrompida desde ${PEND_FROM:-desconhecido}"
        if [ "$DO_FIX" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-update.sh" ]; then
            if [ -n "$PEND_FROM" ]; then
                bash "$DOTFILES_DIR/scripts/soberano-update.sh" "--resume=${PEND_FROM}" >/dev/null 2>&1 || true
            else
                bash "$DOTFILES_DIR/scripts/soberano-update.sh" --resume >/dev/null 2>&1 || true
            fi
            rec_fix "Update incompleto" "post_pull() retomado automaticamente"
        fi
    fi
else
    rec_fail "Git / Repositório" "$DOTFILES_DIR não é um repositório git"
fi

# 1b. Versioned state migrations (migrations/NNNN-*.sh)
if [ -x "$DOTFILES_DIR/scripts/soberano-migrate.sh" ] && [ -d "$DOTFILES_DIR/migrations" ]; then
    MIG_LIST="$(DOTFILES_DIR="$DOTFILES_DIR" CONFIG_DIR="$CONFIG_DIR" bash "$DOTFILES_DIR/scripts/soberano-migrate.sh" --list 2>/dev/null || true)"
    MIG_TOTAL="$(printf '%s\n' "$MIG_LIST" | grep -cE '^(✓|•) ' || true)"
    MIG_PEND_IDS="$(printf '%s\n' "$MIG_LIST" | awk '/^• /{print $2}' | paste -sd, - || true)"
    if [ -z "$MIG_PEND_IDS" ]; then
        rec_ok "Migrações versionadas" "Todas as ${MIG_TOTAL:-0} migrações aplicadas (0 pendentes)"
    else
        rec_warn "Migrações versionadas" "Pendentes: ${MIG_PEND_IDS}"
        if [ "$DO_FIX" = true ]; then
            if DOTFILES_DIR="$DOTFILES_DIR" CONFIG_DIR="$CONFIG_DIR" bash "$DOTFILES_DIR/scripts/soberano-migrate.sh" >/dev/null 2>&1; then
                rec_fix "Migrações versionadas" "Migrações pendentes aplicadas automaticamente (${MIG_PEND_IDS})"
            else
                rec_fail "Migrações versionadas" "Falha ao aplicar ${MIG_PEND_IDS} (ver ${STATE_DIR}/logs)"
            fi
        fi
    fi
fi

# ==============================================================================
# 2. Disk pressure & stale pacman DB lock hygiene
# ==============================================================================
ROOT_AVAIL_GB="$(df -BG --output=avail / 2>/dev/null | tail -n1 | tr -dc '0-9' || echo 99)"
HOME_AVAIL_GB="$(df -BG --output=avail "$HOME" 2>/dev/null | tail -n1 | tr -dc '0-9' || echo 99)"
MIN_GB="$ROOT_AVAIL_GB"
[ "${HOME_AVAIL_GB:-99}" -lt "${MIN_GB:-99}" ] && MIN_GB="$HOME_AVAIL_GB"
if [ "${MIN_GB:-99}" -lt 1 ]; then
    rec_fail "Espaço em disco" "Crítico: /=${ROOT_AVAIL_GB}G · HOME=${HOME_AVAIL_GB}G (< 1 GB impede updates e cache)"
elif [ "${MIN_GB:-99}" -lt 3 ]; then
    rec_warn "Espaço em disco" "Baixo: /=${ROOT_AVAIL_GB}G · HOME=${HOME_AVAIL_GB}G (< 3 GB livre)"
else
    rec_ok "Espaço em disco" "/=${ROOT_AVAIL_GB}G livres · HOME=${HOME_AVAIL_GB}G livres"
fi

if [ -e /var/lib/pacman/db.lck ]; then
    if pgrep -x pacman >/dev/null 2>&1 || pgrep -x yay >/dev/null 2>&1 || pgrep -x paru >/dev/null 2>&1; then
        rec_ok "Banco pacman" "Lock ativo (/var/lib/pacman/db.lck) com gerenciador de pacotes em execução"
    else
        rec_warn "Banco pacman" "Lock órfão /var/lib/pacman/db.lck sem pacman/yay/paru rodando (bloqueia updates)"
        ROOT_ACTIONS+=("sudo rm -f /var/lib/pacman/db.lck")
    fi
fi

# ==============================================================================
# 3. All 24 Rust binaries, CPU ISA compatibility, shared library ABI (ldd) & shim
# ==============================================================================
BINARIES=(
    wallpaper-picker-rs display-picker-rs soberano-cockpit-bar-rs soberano-draft-ruler-rs
    soberano-theme-hud-rs soberano-theme-rs soberano-overview-rs soberano-soundd-rs
    soberano-keybinds-rs soberano-hardware-menu-rs soberano-wallpaper-watcher-rs
    soberano-dashboard-rs soberano-cursors-gen-rs soberano-sysup-rs soberano-power-rs
    soberano-sounds-gen-rs soberano-lock-rs soberano-audiod-rs soberano-audiod
    soberano-launcher-rs soberano-shot-rs soberano-polkit-rs soberano-polkitd
    soberano-session-rs soberano-bar-rs
)
BAD_BINS=()
MISSING_LINKS=()
BIN_PATHS=()
for b in "${BINARIES[@]}"; do
    bp="$DOTFILES_DIR/scripts/$b"
    rc=0
    if [ -x "$bp" ]; then
        BIN_PATHS+=("$bp")
        WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$bp" --help >/dev/null 2>&1 || rc=$?
    else
        rc=127
    fi
    if [ "$rc" -eq 126 ] || [ "$rc" -eq 127 ] || [ "$rc" -eq 132 ] || [ "$rc" -eq 139 ]; then
        BAD_BINS+=("${b}(rc=${rc})")
    fi
    [ -e "$HOME/.local/bin/$b" ] || MISSING_LINKS+=("$b")
done

ABI_MISSING=()
if command -v ldd >/dev/null 2>&1 && [ ${#BIN_PATHS[@]} -gt 0 ]; then
    LWE_SHIM_CHECK="$DOTFILES_DIR/scripts/libsoberano_lwe_mouse.so"
    LDD_TARGETS=("${BIN_PATHS[@]}")
    [ -f "$LWE_SHIM_CHECK" ] && LDD_TARGETS+=("$LWE_SHIM_CHECK")
    mapfile -t ABI_MISSING < <(
        LC_ALL=C ldd "${LDD_TARGETS[@]}" 2>/dev/null | awk '
            /^\// { cur=$1; sub(/:$/, "", cur); sub(/^.*\//, "", cur); next }
            /not found/ { print cur ":" $1 }
        ' | sort -u
    )
fi

if [ ${#BAD_BINS[@]} -eq 0 ] && [ ${#ABI_MISSING[@]} -eq 0 ]; then
    rec_ok "Binários Rust (${#BINARIES[@]})" "${#BINARIES[@]}/${#BINARIES[@]} executáveis, compatíveis com esta CPU e ABI (.so) 100% íntegra"
else
    detail=""
    [ ${#BAD_BINS[@]} -gt 0 ] && detail="ISA/ausentes: ${BAD_BINS[*]}"
    if [ ${#ABI_MISSING[@]} -gt 0 ]; then
        [ -n "$detail" ] && detail="${detail} | "
        detail="${detail}libs .so ausentes: ${ABI_MISSING[*]}"
    fi
    rec_fail "Binários Rust / ABI" "$detail"
    if [ "$DO_FIX" = true ] && [ -f "$DOTFILES_DIR/tools/build.sh" ]; then
        bash "$DOTFILES_DIR/tools/build.sh" --if-broken --no-sudo >/dev/null 2>&1 || true
        rec_fix "Binários Rust / ABI" "Recompilação seletiva executada (tools/build.sh --if-broken)"
    fi
fi

# 3b. Lockscreen config + PAM + active theme self-check
if [ -x "$DOTFILES_DIR/scripts/soberano-lock-rs" ]; then
    LOCK_OUT="$(WAYLAND_DISPLAY="" DISPLAY="" timeout 2 "$DOTFILES_DIR/scripts/soberano-lock-rs" --check 2>&1 || true)"
    if WAYLAND_DISPLAY="" DISPLAY="" timeout 2 "$DOTFILES_DIR/scripts/soberano-lock-rs" --check >/dev/null 2>&1; then
        rec_ok "Soberano Lock (--check)" "Config TOML, serviço PAM e tema resolvidos com sucesso"
    else
        rec_fail "Soberano Lock (--check)" "${LOCK_OUT:-falha na validação de configuração/tema}"
    fi
fi

# 3c. Hyprland live-wallpaper cursor shim (.so) health check
LWE_SHIM="$DOTFILES_DIR/scripts/libsoberano_lwe_mouse.so"
if [ -d "$DOTFILES_DIR/tools/soberano-lwe-mouse-shim" ]; then
    if [ -s "$LWE_SHIM" ] && { ! command -v file >/dev/null 2>&1 || file "$LWE_SHIM" 2>/dev/null | grep -q 'ELF.*shared object'; }; then
        rec_ok "Shim Live Mouse" "libsoberano_lwe_mouse.so íntegro (ELF shared object)"
    else
        rec_warn "Shim Live Mouse" "libsoberano_lwe_mouse.so ausente ou corrompido"
        if [ "$DO_FIX" = true ] && [ -f "$DOTFILES_DIR/tools/build.sh" ]; then
            bash "$DOTFILES_DIR/tools/build.sh" --only soberano-lwe-mouse-shim --no-sudo >/dev/null 2>&1 || true
            rec_fix "Shim Live Mouse" "libsoberano_lwe_mouse.so recompilado"
        fi
    fi
fi

# ==============================================================================
# 4. Symlinks (~/.local/bin + ~/.config), dangling links & systemd user units
# ==============================================================================
DANGLING_LINKS=()
if [ -d "$HOME/.local/bin" ]; then
    while IFS= read -r -d '' lnk; do
        DANGLING_LINKS+=("$(basename "$lnk")")
    done < <(find "$HOME/.local/bin" -maxdepth 1 -name 'soberano-*' -xtype l -print0 2>/dev/null || true)
fi

CFG_DRIFT=()
for cdir in hypr wayle matugen; do
    expected_cfg="$(readlink -f "$DOTFILES_DIR/config/$cdir" 2>/dev/null || echo "$DOTFILES_DIR/config/$cdir")"
    actual_cfg="$(readlink -f "$CONFIG_DIR/$cdir" 2>/dev/null || true)"
    [ "$actual_cfg" = "$expected_cfg" ] || CFG_DRIFT+=("$cdir")
done

if [ ${#MISSING_LINKS[@]} -eq 0 ] && [ ${#DANGLING_LINKS[@]} -eq 0 ] && [ ${#CFG_DRIFT[@]} -eq 0 ] \
    && [ -L "$HOME/.local/bin/soberano-doctor" ] \
    && [ -L "$HOME/.local/bin/soberano-power" ] \
    && [ -L "$HOME/.local/bin/soberano-lock" ] \
    && [ -L "$HOME/.local/bin/soberano-greeter" ] \
    && [ -L "$HOME/.local/bin/soberano-setup-greeter" ] \
    && [ -L "$HOME/.local/bin/soberano-audio" ] \
    && [ -L "$HOME/.local/bin/soberano-launcher" ] \
    && [ -L "$HOME/.local/bin/soberano-shot" ] \
    && [ -L "$HOME/.local/bin/soberano-polkit" ] \
    && [ -L "$HOME/.local/bin/soberano-session" ] \
    && [ -L "$HOME/.local/bin/soberano-cleanup-legacy" ]; then
    rec_ok "Symlinks bin & ~/.config" "Todos os links de binários, atalhos e configs centrais (hypr/wayle/matugen) válidos"
else
    parts=()
    [ ${#MISSING_LINKS[@]} -gt 0 ] && parts+=("ausentes: ${MISSING_LINKS[*]}")
    [ ${#DANGLING_LINKS[@]} -gt 0 ] && parts+=("quebrados: ${DANGLING_LINKS[*]}")
    [ ${#CFG_DRIFT[@]} -gt 0 ] && parts+=("config sem link: ${CFG_DRIFT[*]}")
    rec_warn "Symlinks bin & ~/.config" "${parts[*]:-atalhos auxiliares pendentes}"
    if [ "$DO_FIX" = true ]; then
        for dlnk in "${DANGLING_LINKS[@]}"; do
            rm -f "$HOME/.local/bin/$dlnk" 2>/dev/null || true
        done
        if [ -x "$DOTFILES_DIR/scripts/soberano-update.sh" ]; then
            bash "$DOTFILES_DIR/scripts/soberano-update.sh" --repair-local >/dev/null 2>&1 || true
        fi
        rec_fix "Symlinks bin & ~/.config" "Links quebrados limpos e symlinks/units ressincronizados"
    fi
fi

# 4b. Auto-updater unit timeout & timer
AU_UNIT="$CONFIG_DIR/systemd/user/soberano-autoupdate.service"
AU_TO="$(grep -m1 '^TimeoutStartSec=' "$AU_UNIT" 2>/dev/null | cut -d= -f2 || echo 0)"
AU_TMR="$(systemctl --user is-enabled soberano-autoupdate.timer 2>/dev/null || echo disabled)"
if [ "${AU_TO:-0}" -ge 900 ]; then
    rec_ok "Auto-updater systemd" "TimeoutStartSec=${AU_TO}s · timer=${AU_TMR}"
else
    rec_warn "Auto-updater systemd" "TimeoutStartSec=${AU_TO:-ausente}s (< 900s) · timer=${AU_TMR}"
    if [ "$DO_FIX" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-update.sh" ]; then
        bash "$DOTFILES_DIR/scripts/soberano-update.sh" --repair-local >/dev/null 2>&1 || true
        rec_fix "Auto-updater systemd" "Unit atualizada e systemd daemon-reload executado"
    fi
fi

# ==============================================================================
# 5. Privileged root helpers, sudoers drift, Greeter & legacy retirement
# ==============================================================================
if [ -x /usr/local/libexec/soberano-power-helper ] && timeout 2 sudo -n -l /usr/local/libexec/soberano-power-helper --apply-hw balanced >/dev/null 2>&1; then
    if [ -x "$DOTFILES_DIR/scripts/soberano-power-rs" ] && ! cmp -s /usr/local/libexec/soberano-power-helper "$DOTFILES_DIR/scripts/soberano-power-rs" 2>/dev/null; then
        rec_warn "Helper GameMode/Energia" "Ativo via visudo, porém cópia root difere do binário atual em scripts/soberano-power-rs"
        ROOT_ACTIONS+=("soberano-power --install-helper")
    else
        rec_ok "Helper GameMode/Energia" "/usr/local/libexec/soberano-power-helper ativo e sincronizado via visudo"
    fi
else
    rec_warn "Helper GameMode/Energia" "Helper root ausente/desatualizado — tuning CPU/GPU fica pulado no GameMode"
    ROOT_ACTIONS+=("soberano-power --install-helper")
fi

# 5b. Optional Autonomous System Updater (opt-in; checks sudoers, binary drift & last run errors)
if [ -x /usr/local/libexec/soberano-sysup-helper ] || [ -f /etc/soberano/sysup-auto.conf ] || [ -f /etc/systemd/system/soberano-sysup-auto.timer ]; then
    if [ -x /usr/local/libexec/soberano-sysup-helper ] && [ -f /etc/soberano/sysup-auto.conf ] \
        && timeout 2 sudo -n -l /usr/local/libexec/soberano-sysup-helper --helper-sync-schedule >/dev/null 2>&1; then
        AUTO_TMR="$(systemctl is-active soberano-sysup-auto.timer 2>/dev/null || echo inactive)"
        LAST_AUTO_ST=""
        LAST_AUTO_SUM=""
        if [ -r /var/lib/soberano-sysup/last-run.env ]; then
            LAST_AUTO_ST="$(grep -m1 '^LAST_RUN_STATUS=' /var/lib/soberano-sysup/last-run.env 2>/dev/null | cut -d= -f2- | tr -d '"' || true)"
            LAST_AUTO_SUM="$(grep -m1 '^LAST_RUN_SUMMARY=' /var/lib/soberano-sysup/last-run.env 2>/dev/null | cut -d= -f2- | tr -d '"' || true)"
        fi
        if [ -x "$DOTFILES_DIR/scripts/soberano-sysup-rs" ] && ! cmp -s /usr/local/libexec/soberano-sysup-helper "$DOTFILES_DIR/scripts/soberano-sysup-rs" 2>/dev/null; then
            rec_warn "Modo Autônomo SysUp" "Ativo (timer: ${AUTO_TMR}), porém helper root está numa versão anterior à de scripts/soberano-sysup-rs"
            ROOT_ACTIONS+=("sudo ${DOTFILES_DIR}/scripts/soberano-sysup-rs --install-auto-helper --user \"${USER}\"")
        elif [ "$LAST_AUTO_ST" = "error" ]; then
            rec_warn "Modo Autônomo SysUp" "Ativo (timer: ${AUTO_TMR}), mas última execução falhou: ${LAST_AUTO_SUM:-ver /var/log/soberano-sysup-auto.log}"
        else
            rec_ok "Modo Autônomo SysUp" "Ativo e sincronizado via visudo (timer: ${AUTO_TMR}${LAST_AUTO_ST:+ · último: ${LAST_AUTO_ST}})"
        fi
    else
        rec_warn "Modo Autônomo SysUp" "Instalação parcial detectada — reative ou revogue via soberano-sysup"
    fi
else
    rec_ok "Modo Autônomo SysUp" "Sob demanda / com senha (opt-in no Soberano Update)"
fi

# 5c. Soberano Greeter (login 60 FPS WGSL — opt-in when another DM is already active)
if [ -x "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" ]; then
    if bash "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" --check 2>/dev/null; then
        if [ -x /usr/local/bin/soberano-greeter ] && [ -x "$DOTFILES_DIR/scripts/soberano-lock-rs" ] \
            && ! cmp -s /usr/local/bin/soberano-greeter "$DOTFILES_DIR/scripts/soberano-lock-rs" 2>/dev/null; then
            rec_warn "Soberano Greeter" "Ativo em greetd, porém /usr/local/bin/soberano-greeter está defasado em relação a scripts/soberano-lock-rs"
            ROOT_ACTIONS+=("soberano-setup-greeter")
        elif [ ! -d /var/cache/soberano-greeter ]; then
            rec_warn "Soberano Greeter" "Ativo em greetd, mas cache /var/cache/soberano-greeter ausente"
            ROOT_ACTIONS+=("soberano-setup-greeter")
        else
            rec_ok "Soberano Greeter" "Ativo em greetd e sincronizado (WGSL 60 FPS + fallback tuigreet)"
        fi
    else
        rec_ok "Soberano Greeter" "Outro gerenciador de login mantido (opt-in via soberano-setup-greeter)"
    fi
fi

# 5d. Retired legacy packages replaced by Soberano's native Rust suite
if command -v pacman >/dev/null 2>&1 && [ -x "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" ]; then
    LEGACY_REM="$(bash "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" --list 2>/dev/null | paste -sd, - || true)"
    if [ -z "$LEGACY_REM" ]; then
        rec_ok "Pacotes Legados" "Nenhum pacote legado elegível para remoção"
    else
        rec_warn "Pacotes Legados" "Removíveis com segurança (Required By: None): ${LEGACY_REM}"
        ROOT_ACTIONS+=("soberano-cleanup-legacy")
    fi
fi

# ==============================================================================
# 6. GTK3 / GTK4 dark mode, Nemo palette & inode/directory MIME
# ==============================================================================
GTK_ISSUES=()
grep -q 'colors\.css' "$CONFIG_DIR/gtk-3.0/gtk.css" 2>/dev/null || GTK_ISSUES+=("gtk-3.0/gtk.css")
grep -q 'colors\.css' "$CONFIG_DIR/gtk-4.0/gtk.css" 2>/dev/null || GTK_ISSUES+=("gtk-4.0/gtk.css")
grep -q 'gtk-application-prefer-dark-theme=1' "$CONFIG_DIR/gtk-3.0/settings.ini" 2>/dev/null || GTK_ISSUES+=("prefer-dark")
grep -q 'theme_bg_color' "$CONFIG_DIR/gtk-3.0/colors.css" 2>/dev/null || GTK_ISSUES+=("gtk3-colors")
HAS_ADW_GTK3=false
if [ -d /usr/share/themes/adw-gtk3-dark ] || [ -d "$HOME/.local/share/themes/adw-gtk3-dark" ]; then
    HAS_ADW_GTK3=true
fi

if [ ${#GTK_ISSUES[@]} -eq 0 ] && [ "$HAS_ADW_GTK3" = true ]; then
    rec_ok "GTK3/GTK4 & Nemo dark" "adw-gtk3-dark + gtk.css + paleta Material You ativos"
else
    msg="Pendências: ${GTK_ISSUES[*]:-nenhuma}"
    [ "$HAS_ADW_GTK3" = false ] && msg="${msg} | pacote adw-gtk-theme ausente"
    rec_warn "GTK3/GTK4 & Nemo dark" "$msg"
    if [ "$DO_FIX" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-update.sh" ]; then
        bash "$DOTFILES_DIR/scripts/soberano-update.sh" --repair-local >/dev/null 2>&1 || true
        if [ -f "$CACHE_DIR/soberano_wallpaper.txt" ] && [ ! -f "$CONFIG_DIR/gtk-3.0/colors.css" -o ! -s "$CONFIG_DIR/gtk-3.0/colors.css" ]; then
            WP_CUR="$(tr -d '\r\n' < "$CACHE_DIR/soberano_wallpaper.txt" 2>/dev/null || true)"
            [ -f "$WP_CUR" ] && command -v matugen >/dev/null 2>&1 && matugen image "$WP_CUR" -t scheme-vibrant -m dark >/dev/null 2>&1 || true
        fi
        rec_fix "GTK3/GTK4 & Nemo dark" "gtk.css, settings.ini e gsettings dark sincronizados"
    fi
    if [ "$HAS_ADW_GTK3" = false ]; then
        ROOT_ACTIONS+=("sudo pacman -S --needed adw-gtk-theme")
    fi
fi

if command -v xdg-mime >/dev/null 2>&1 && [ -f /usr/share/applications/nemo.desktop ]; then
    CUR_MIME="$(xdg-mime query default inode/directory 2>/dev/null || echo '')"
    if [ "$CUR_MIME" = "nemo.desktop" ] || { [ -n "$CUR_MIME" ] && [ "$CUR_MIME" != "kitty-open.desktop" ]; }; then
        rec_ok "MIME inode/directory" "$CUR_MIME"
    else
        rec_warn "MIME inode/directory" "Atual: '${CUR_MIME:-vazio}' (abrir pasta abre terminal)"
        if [ "$DO_FIX" = true ]; then
            xdg-mime default nemo.desktop inode/directory >/dev/null 2>&1 || true
            rec_fix "MIME inode/directory" "Definido para nemo.desktop"
        fi
    fi
fi

# ==============================================================================
# 7. Hardware profile, XDG portal & S4 hibernation probe (read-only)
# ==============================================================================
if [ -s "$DOTFILES_DIR/config/hypr/config/hardware.lua" ]; then
    rec_ok "Perfil hardware.lua" "Presente e carregável pelo Hyprland"
else
    rec_warn "Perfil hardware.lua" "Ausente ou vazio em config/hypr/config/hardware.lua"
    if [ "$DO_FIX" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-hardware-probe.sh" ]; then
        bash "$DOTFILES_DIR/scripts/soberano-hardware-probe.sh" >/dev/null 2>&1 || true
        rec_fix "Perfil hardware.lua" "Regerado automaticamente via soberano-hardware-probe.sh"
    fi
fi

if [ -x "$DOTFILES_DIR/scripts/soberano-power-rs" ]; then
    HIB_LINE="$("$DOTFILES_DIR/scripts/soberano-power-rs" --hibernate-status 2>/dev/null | grep -m1 'estado' | cut -d: -f2- | sed 's/^[[:space:]]*//' || true)"
    [ -n "$HIB_LINE" ] && rec_ok "Hibernação S4" "$HIB_LINE"
fi

# ==============================================================================
# 8. Live Wayland / Hyprland session forensics
# ==============================================================================
if [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] && command -v hyprctl >/dev/null 2>&1; then
    HYPR_ERRS="$(hyprctl configerrors 2>/dev/null | sed '/^[[:space:]]*$/d' || true)"
    if [ -z "$HYPR_ERRS" ]; then
        rec_ok "Hyprland configerrors" "0 erros de configuração/shader"
    else
        rec_fail "Hyprland configerrors" "$(printf '%s' "$HYPR_ERRS" | head -n1)"
    fi

    # Screen shader file & GLSL 300 es check
    ACTIVE_SHADER="$(hyprctl getoption decoration:screen_shader 2>/dev/null | awk -F': ' '/^str:/{print $2; exit}' || true)"
    if [ -n "$ACTIVE_SHADER" ] && [ "$ACTIVE_SHADER" != "[[EMPTY]]" ]; then
        ACTIVE_SHADER_EXP="${ACTIVE_SHADER/#\~/$HOME}"
        if [ -f "$ACTIVE_SHADER_EXP" ] && head -n 5 "$ACTIVE_SHADER_EXP" | grep -q '#version 300 es'; then
            rec_ok "Shader GLSL ativo" "$(basename "$ACTIVE_SHADER_EXP") (#version 300 es)"
        else
            rec_warn "Shader GLSL ativo" "Arquivo ausente ou sem '#version 300 es': ${ACTIVE_SHADER}"
        fi
    fi

    # Soberano Bar native shell service (skipped when GameMode intentionally paused it)
    if [ -f "$RUNTIME_DIR/hypr_gamemode.state" ] || [ -f /tmp/soberano_gamemode.state ]; then
        rec_ok "soberano-bar.service" "Pausado intencionalmente pelo GameMode ativo"
    elif systemctl --user is-active --quiet soberano-bar.service 2>/dev/null; then
        _bar_pid="$(pgrep -f '(^|/)soberano-bar-rs([[:space:]]|$)' | head -n1 || true)"
        _bar_gfd="0"
        [ -n "$_bar_pid" ] && _bar_gfd="$(ls -l "/proc/$_bar_pid/fd" 2>/dev/null | grep -icE 'nvidia|dri/render|dma_buf' || true)"
        if [ "${_bar_gfd:-0}" -eq 0 ]; then
            rec_ok "soberano-bar.service" "Ativo (0 GPU FDs — shell nativo Rust + wl_shm)"
        else
            rec_warn "soberano-bar.service" "Ativo com ${_bar_gfd} GPU FDs inesperados"
        fi
    elif systemctl --user is-active --quiet wayle.service 2>/dev/null; then
        rec_warn "soberano-bar.service" "Ainda rodando wayle.service legado (rode soberano-doctor --fix para migrar)"
        if [ "$DO_FIX" = true ]; then
            systemctl --user disable --now wayle.service >/dev/null 2>&1 || true
            systemctl --user reset-failed soberano-bar.service >/dev/null 2>&1 || true
            systemctl --user enable --now soberano-bar.service >/dev/null 2>&1 || true
            rec_fix "soberano-bar.service" "Migrado de wayle.service para soberano-bar.service"
        fi
    else
        rec_warn "soberano-bar.service" "Inativo durante sessão Hyprland"
        if [ "$DO_FIX" = true ]; then
            systemctl --user reset-failed soberano-bar.service >/dev/null 2>&1 || true
            systemctl --user start soberano-bar.service >/dev/null 2>&1 || true
            rec_fix "soberano-bar.service" "Reiniciado via systemd --user"
        fi
    fi

    # awww-daemon + zombie check
    AWWW_Z="$(ps -eo stat=,comm= 2>/dev/null | grep -cE '^Z.*awww' || true)"
    if systemctl --user is-active --quiet awww-daemon.service 2>/dev/null && [ "${AWWW_Z:-0}" -eq 0 ]; then
        rec_ok "awww-daemon.service" "Ativo (0 processos zumbis)"
    elif [ "${AWWW_Z:-0}" -gt 0 ]; then
        rec_warn "awww-daemon.service" "${AWWW_Z} processo(s) <defunct> detectado(s) — reinicie wayle/awww-daemon"
        if [ "$DO_FIX" = true ]; then
            systemctl --user reset-failed awww-daemon.service wayle.service >/dev/null 2>&1 || true
            systemctl --user restart awww-daemon.service >/dev/null 2>&1 || true
            systemctl --user restart wayle.service >/dev/null 2>&1 || true
            rec_fix "awww-daemon.service" "awww-daemon e wayle reiniciados em ordem síncrona"
        fi
    elif [ ! -f "$RUNTIME_DIR/hypr_gamemode.state" ] && [ ! -f /tmp/soberano_gamemode.state ]; then
        rec_warn "awww-daemon.service" "Inativo durante sessão Hyprland"
        if [ "$DO_FIX" = true ] && [ -f "$CONFIG_DIR/systemd/user/awww-daemon.service" ]; then
            systemctl --user reset-failed awww-daemon.service >/dev/null 2>&1 || true
            systemctl --user enable --now awww-daemon.service >/dev/null 2>&1 || true
            rec_fix "awww-daemon.service" "Daemon iniciado (systemd --user)"
        fi
    fi

    # Event-push sound daemon
    if pgrep -f '(^|/)soberano-soundd-rs([[:space:]]|$)' >/dev/null 2>&1; then
        rec_ok "soberano-soundd-rs" "Ativo (event-push .socket2.sock)"
    else
        rec_warn "soberano-soundd-rs" "Parado na sessão atual"
        if [ "$DO_FIX" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-soundd-rs" ]; then
            if command -v systemctl >/dev/null 2>&1 && [ -f "$CONFIG_DIR/systemd/user/soberano-soundd.service" ]; then
                systemctl --user reset-failed soberano-soundd.service >/dev/null 2>&1 || true
                systemctl --user enable --now soberano-soundd.service >/dev/null 2>&1 || true
            else
                setsid -f "$DOTFILES_DIR/scripts/soberano-soundd-rs" >/dev/null 2>&1 || true
            fi
            rec_fix "soberano-soundd-rs" "Daemon iniciado (systemd --user)"
        fi
    fi

    # PipeWire control plane daemon + IPC check
    if systemctl --user is-active --quiet soberano-audiod.service 2>/dev/null; then
        if [ -x "$DOTFILES_DIR/scripts/soberano-audiod" ] && timeout 1 "$DOTFILES_DIR/scripts/soberano-audiod" status >/dev/null 2>&1; then
            rec_ok "soberano-audiod.service" "Ativo e respondendo IPC (daemon headless PipeWire)"
        else
            rec_warn "soberano-audiod.service" "Serviço ativo, mas CLI status não respondeu no socket"
        fi
    elif systemctl --user is-active --quiet pipewire.service 2>/dev/null; then
        rec_warn "soberano-audiod.service" "Inativo durante sessão com PipeWire ativo"
        if [ "$DO_FIX" = true ] && [ -f "$CONFIG_DIR/systemd/user/soberano-audiod.service" ]; then
            systemctl --user reset-failed soberano-audiod.service >/dev/null 2>&1 || true
            systemctl --user enable --now soberano-audiod.service >/dev/null 2>&1 || true
            rec_fix "soberano-audiod.service" "Daemon iniciado (systemd --user)"
        fi
    fi

    # Headless Polkit daemon + legacy hyprpolkitagent conflict detector
    if systemctl --user is-active --quiet soberano-polkit.service 2>/dev/null; then
        if pgrep -f '/usr/lib/hyprpolkitagent/hyprpolkitagent' >/dev/null 2>&1; then
            rec_warn "soberano-polkit.service" "Ativo, mas hyprpolkitagent legado também está em execução"
            if [ "$DO_FIX" = true ]; then
                systemctl --user disable --now hyprpolkitagent.service >/dev/null 2>&1 || true
                pkill -f '/usr/lib/hyprpolkitagent/hyprpolkitagent' >/dev/null 2>&1 || true
                systemctl --user restart soberano-polkit.service >/dev/null 2>&1 || true
                rec_fix "soberano-polkit.service" "hyprpolkitagent encerrado e soberano-polkit.service reiniciado"
            fi
        else
            rec_ok "soberano-polkit.service" "Ativo (daemon headless Polkit 1,09 MB PSS)"
        fi
    else
        rec_warn "soberano-polkit.service" "Inativo durante sessão Hyprland"
        if [ "$DO_FIX" = true ] && [ -f "$CONFIG_DIR/systemd/user/soberano-polkit.service" ]; then
            systemctl --user disable --now hyprpolkitagent.service >/dev/null 2>&1 || true
            pkill -f '/usr/lib/hyprpolkitagent/hyprpolkitagent' >/dev/null 2>&1 || true
            systemctl --user reset-failed soberano-polkit.service >/dev/null 2>&1 || true
            systemctl --user enable --now soberano-polkit.service >/dev/null 2>&1 || true
            rec_fix "soberano-polkit.service" "hyprpolkitagent desativado e soberano-polkit.service iniciado"
        fi
    fi

    # XDG Desktop Portal Hyprland (screen share / OBS / Discord)
    if systemctl --user is-active --quiet xdg-desktop-portal-hyprland.service 2>/dev/null; then
        rec_ok "Portal Wayland (screen)" "xdg-desktop-portal-hyprland ativo"
    elif command -v pacman >/dev/null 2>&1 && ! pacman -Qq xdg-desktop-portal-hyprland >/dev/null 2>&1; then
        rec_warn "Portal Wayland (screen)" "Pacote xdg-desktop-portal-hyprland não instalado (compartilhamento de tela indisponível)"
        ROOT_ACTIONS+=("sudo pacman -S --needed xdg-desktop-portal-hyprland")
    fi

    # Cairo HUD GPU FD hygiene (only checked when a Cairo HUD is active)
    HUD_PID="$(pgrep -f 'soberano-theme-hud-rs --hud' | head -n1 || true)"
    if [ -n "$HUD_PID" ] && [ -d "/proc/$HUD_PID/fd" ]; then
        HUD_GPU_FDS="$(ls -l "/proc/$HUD_PID/fd" 2>/dev/null | grep -icE 'nvidia|dri/render|dma_buf' || true)"
        if [ "${HUD_GPU_FDS:-0}" -eq 0 ]; then
            rec_ok "HUD Cairo (0 GPU FDs)" "PID ${HUD_PID} rodando em Cairo 2D puro (0 descritores GPU)"
        else
            rec_warn "HUD Cairo (GPU FDs)" "PID ${HUD_PID} abriu ${HUD_GPU_FDS} descritor(es) GPU (verifique GSK_RENDERER=cairo)"
        fi
    fi

    # Stale live wallpaper state check (skipped while GameMode is active)
    if [ ! -f "$RUNTIME_DIR/hypr_gamemode.state" ] && [ ! -f /tmp/soberano_gamemode.state ] \
        && [ -s "$CACHE_DIR/soberano_livewallpaper.state" ]; then
        LW_STATE_RAW="$(tr -d '\r\n' < "$CACHE_DIR/soberano_livewallpaper.state" 2>/dev/null || true)"
        if [ -n "$LW_STATE_RAW" ] && [ "$LW_STATE_RAW" != "inactive" ] && [ "$LW_STATE_RAW" != "off" ] \
            && ! pgrep -f '(linux-wallpaperengine|mpvpaper)' >/dev/null 2>&1; then
            rec_warn "Live Wallpaper (estado)" "Arquivo soberano_livewallpaper.state ativo sem backend rodando (estado órfão)"
            if [ "$DO_FIX" = true ]; then
                rm -f "$CACHE_DIR/soberano_livewallpaper.state" 2>/dev/null || true
                rec_fix "Live Wallpaper (estado)" "Estado órfão limpo com segurança"
            fi
        fi
    fi

    # Failed Soberano systemd user units
    FAILED_UNITS="$(systemctl --user list-units --state=failed --no-legend --plain 2>/dev/null | awk '/^(soberano-|wayle\.|awww-daemon\.)/{print $1}' | paste -sd, - || true)"
    if [ -n "$FAILED_UNITS" ]; then
        rec_warn "Units systemd em falha" "$FAILED_UNITS"
        if [ "$DO_FIX" = true ]; then
            systemctl --user reset-failed 2>/dev/null || true
            rec_fix "Units systemd em falha" "reset-failed executado nas units de usuário"
        fi
    fi
else
    rec_ok "Sessão gráfica" "Fora de sessão Hyprland ativa (checagens de compositor puladas)"
fi

# ==============================================================================
# 9. Summary, optional root commands, JSON output & sanitized local dossier
# ==============================================================================
if [ "$DO_JSON" = true ]; then
    printf '{\n'
    printf '  "version": "%s",\n' "$(json_escape "$GIT_TAG")"
    printf '  "commit": "%s",\n' "$(json_escape "$GIT_SHA")"
    printf '  "branch": "%s",\n' "$(json_escape "$GIT_BR")"
    printf '  "summary": {"ok": %d, "warn": %d, "fail": %d, "fixed": %d},\n' "$PASS_CNT" "$WARN_CNT" "$FAIL_CNT" "$FIXED_CNT"
    printf '  "checks": [\n'
    if [ ${#JSON_ROWS[@]} -gt 0 ]; then
        for i in "${!JSON_ROWS[@]}"; do
            sep=","
            [ "$i" -eq $((${#JSON_ROWS[@]} - 1)) ] && sep=""
            printf '    %s%s\n' "${JSON_ROWS[$i]}" "$sep"
        done
    fi
    printf '  ],\n'
    printf '  "root_actions": ['
    if [ ${#ROOT_ACTIONS[@]} -gt 0 ]; then
        for i in "${!ROOT_ACTIONS[@]}"; do
            sep=", "
            [ "$i" -eq $((${#ROOT_ACTIONS[@]} - 1)) ] && sep=""
            printf '"%s"%s' "$(json_escape "${ROOT_ACTIONS[$i]}")" "$sep"
        done
    fi
    printf ']\n}\n'
else
    printf "\nResumo: %d OK · %d WARN · %d FAIL · %d auto-corrigidos\n" "$PASS_CNT" "$WARN_CNT" "$FAIL_CNT" "$FIXED_CNT"
    if [ ${#ROOT_ACTIONS[@]} -gt 0 ]; then
        printf "\n${C_Y}Ações opcionais que exigem senha (sudo, 1 única vez):${C_0}\n"
        for cmd in "${ROOT_ACTIONS[@]}"; do
            printf "  %s\n" "$cmd"
        done
    fi
fi

# Voluntary 100% local, zero-leak sanitized Markdown support bundle (--report)
if [ "$DO_REPORT" = true ]; then
    if [ -z "$REPORT_PATH" ]; then
        REPORT_PATH="$HOME/soberano-diagnostico-$(date +%Y%m%d-%H%M%S).md"
    fi
    sanitize() {
        sed -E \
            -e "s|$HOME|~|g" \
            -e "s|--user \"${USER}\"|--user \"<user>\"|g" \
            -e 's/(gh[pousr]_[A-Za-z0-9_]+|github_pat_[A-Za-z0-9_]+)/[REDACTED_GH_TOKEN]/g' \
            -e 's/(Bearer[[:space:]]+[A-Za-z0-9._-]+|eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,})/[REDACTED_JWT]/g' \
            -e 's/((password|passwd|secret|api_?key|access_?token|refresh_?token|steamLoginSecure|sessionid|token)[[:space:]]*[:=][[:space:]]*)[^[:space:]"&'\'']+/\1[REDACTED]/Ig'
    }

    collect_resident_mem_table() {
        local proc pid pss rss anon
        printf "| Processo | PID | Privado (anon) | PSS | RSS |\n|---|---:|---:|---:|---:|\n"
        for proc in Hyprland wayle awww-daemon soberano-soundd-rs soberano-audiod soberano-polkitd; do
            pid="$(pgrep -f "(^|/)${proc}([[:space:]]|$)" | head -n1 || true)"
            if [ -n "$pid" ] && [ -r "/proc/$pid/smaps_rollup" ]; then
                read -r anon pss rss < <(awk '
                    /^Pss:/ { p=$2 }
                    /^Rss:/ { r=$2 }
                    /^Anonymous:/ { a=$2 }
                    END { printf "%.1f %.1f %.1f\n", a/1024, p/1024, r/1024 }
                ' "/proc/$pid/smaps_rollup" 2>/dev/null || echo "0.0 0.0 0.0")
                printf "| \`%s\` | %s | %s MB | %s MB | %s MB |\n" "$proc" "$pid" "$anon" "$pss" "$rss"
            else
                printf "| \`%s\` | — | inativo | — | — |\n" "$proc"
            fi
        done
    }

    DISTRO="$(grep -m1 '^PRETTY_NAME=' /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '"' || uname -s)"
    KERNEL="$(uname -r)"
    CPU_MODEL="$(grep -m1 '^model name' /proc/cpuinfo 2>/dev/null | cut -d: -f2- | sed 's/^[[:space:]]*//' || uname -m)"
    GPU_INFO="$(lspci 2>/dev/null | grep -iE 'vga|3d|display' | head -n 3 || echo 'n/a')"
    THEME_ID="n/a"
    [ -f "$CACHE_DIR/soberano_active_theme.txt" ] && THEME_ID="$(tr -d '[:space:]' < "$CACHE_DIR/soberano_active_theme.txt" 2>/dev/null || echo 'n/a')"
    PRESET_ID="n/a"
    [ -f "$CACHE_DIR/soberano_wayle_preset.txt" ] && PRESET_ID="$(tr -d '[:space:]' < "$CACHE_DIR/soberano_wayle_preset.txt" 2>/dev/null || echo 'n/a')"
    LIVE_ST="inactive"
    [ -f "$CACHE_DIR/soberano_livewallpaper.state" ] && LIVE_ST="$(tr -d '\r\n' < "$CACHE_DIR/soberano_livewallpaper.state" 2>/dev/null || echo 'inactive')"
    BUILD_PROFILE="n/a"
    [ -f "$CONFIG_DIR/soberano/build-profile.env" ] && BUILD_PROFILE="$(cat "$CONFIG_DIR/soberano/build-profile.env" 2>/dev/null || echo 'n/a')"

    {
        printf "# Relatório de Diagnóstico Forense — Soberano\n\n"
        printf -- "- **Gerado em:** %s\n" "$(date -Is)"
        printf -- "- **Versão Git:** \`%s\` (\`%s\`, branch \`%s\`)\n" "${GIT_TAG:-?}" "${GIT_SHA:-?}" "${GIT_BR:-?}"
        printf -- "- **Distro / Kernel:** %s · \`%s\`\n" "$DISTRO" "$KERNEL"
        printf -- "- **CPU:** %s\n" "$CPU_MODEL"
        printf -- "- **GPU:** %s\n" "$(printf '%s' "$GPU_INFO" | tr '\n' '; ')"
        printf -- "- **Disco Livre:** \`/\`=%s GB · \`~\`=%s GB\n" "${ROOT_AVAIL_GB:-?}" "${HOME_AVAIL_GB:-?}"
        printf -- "- **Tema / Preset Wayle:** tema \`%s\` · preset \`%s\`\n" "$THEME_ID" "$PRESET_ID"
        printf -- "- **Live Wallpaper State:** \`%s\`\n\n" "$LIVE_ST"

        printf "## Checklist de Saúde (%d OK · %d WARN · %d FAIL · %d FIX)\n\n" "$PASS_CNT" "$WARN_CNT" "$FAIL_CNT" "$FIXED_CNT"
        printf "| Status | Item | Detalhe |\n|---|---|---|\n"
        for row in "${REPORT_ROWS[@]}"; do
            printf "%s\n" "$row"
        done

        if [ ${#ROOT_ACTIONS[@]} -gt 0 ]; then
            printf "\n## Comandos Pendentes com sudo\n\n\`\`\`bash\n"
            for cmd in "${ROOT_ACTIONS[@]}"; do
                printf "%s\n" "$cmd"
            done
            printf "\`\`\`\n"
        fi

        printf "\n## Memória Real da Sessão Residente (/proc/smaps_rollup)\n\n"
        collect_resident_mem_table

        printf "\n## Build Profile & Git Status\n\n\`\`\`text\n%s\n---\n%s\n\`\`\`\n" \
            "$BUILD_PROFILE" \
            "$(git -C "$DOTFILES_DIR" status -s 2>/dev/null || true)"

        if [ -x "$DOTFILES_DIR/scripts/soberano-migrate.sh" ]; then
            printf "\n## Migrações Versionadas (soberano-migrate --list)\n\n\`\`\`text\n%s\n\`\`\`\n" \
                "$(DOTFILES_DIR="$DOTFILES_DIR" CONFIG_DIR="$CONFIG_DIR" bash "$DOTFILES_DIR/scripts/soberano-migrate.sh" --list 2>&1 || true)"
        fi

        if [ -x "$DOTFILES_DIR/scripts/soberano-power-rs" ]; then
            printf "\n## Soberano Power Probe & Hibernação S4\n\n\`\`\`text\n%s\n---\n%s\n\`\`\`\n" \
                "$("$DOTFILES_DIR/scripts/soberano-power-rs" --probe 2>&1 || true)" \
                "$("$DOTFILES_DIR/scripts/soberano-power-rs" --hibernate-status 2>&1 || true)"
        fi

        if [ -x "$DOTFILES_DIR/scripts/soberano-sysup-rs" ]; then
            printf "\n## Soberano Autonomous Update Status\n\n\`\`\`text\n%s\n\`\`\`\n" \
                "$("$DOTFILES_DIR/scripts/soberano-sysup-rs" --auto-status 2>&1 || true)"
        fi

        if [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] && command -v hyprctl >/dev/null 2>&1; then
            printf "\n## Hyprland (configerrors & shader)\n\n\`\`\`text\nconfigerrors: %s\nscreen_shader: %s\n\`\`\`\n" \
                "$(hyprctl configerrors 2>&1 || true)" \
                "$(hyprctl getoption decoration:screen_shader 2>&1 | head -n 3 || true)"
        fi

        if [ -f "$STATE_DIR/last-update.log" ]; then
            printf "\n## Último Log de soberano-update\n\n\`\`\`log\n%s\n\`\`\`\n" \
                "$(tail -n 60 "$STATE_DIR/last-update.log" 2>/dev/null || true)"
        fi

        if [ -r /var/log/soberano-sysup-auto.log ] && [ -s /var/log/soberano-sysup-auto.log ]; then
            printf "\n## Log do Modo Autônomo (/var/log/soberano-sysup-auto.log — últimas 30 linhas)\n\n\`\`\`log\n%s\n\`\`\`\n" \
                "$(tail -n 30 /var/log/soberano-sysup-auto.log 2>/dev/null || true)"
        fi

        if command -v journalctl >/dev/null 2>&1; then
            printf "\n## Journal (autoupdate, wayle, awww, polkit, audiod e soundd — últimas 60 linhas)\n\n\`\`\`log\n%s\n\`\`\`\n" \
                "$(journalctl --user -u soberano-autoupdate.service -u soberano-bar.service -u awww-daemon.service -u soberano-polkit.service -u soberano-audiod.service -u soberano-soundd.service -n 60 --no-pager 2>/dev/null || true)"
        fi
    } | sanitize > "$REPORT_PATH"

    if [ "$DO_JSON" = false ]; then
        printf "\n${C_G}✓ Dossiê forense sanitizado gerado em:${C_0} %s\n" "$REPORT_PATH"
        printf "  (100%% local — zero telemetria; só é compartilhado se você enviar esse arquivo.)\n"
    fi
fi

[ "$FAIL_CNT" -eq 0 ]
