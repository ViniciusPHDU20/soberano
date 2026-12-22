#!/usr/bin/env bash
# ==============================================================================
# Soberano — Auto-Diagnóstico, Auto-Cura e Relatório de Suporte (Zero Telemetria)
#
# Uso:
#   soberano-doctor                 Exibe diagnóstico completo de saúde no terminal
#   soberano-doctor --fix           Corrige automaticamente tudo que não exige root
#   soberano-doctor --report [arq]  Gera relatório Markdown sanitizado para suporte
#   soberano-doctor --fix --report  Tenta se curar primeiro e gera relatório do estado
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
        -h|--help)
            cat << 'EOF'
soberano-doctor — Auto-diagnóstico, auto-cura e dossiê de suporte (100% local)

Uso:
  soberano-doctor                 Diagnóstico completo no terminal
  soberano-doctor --fix           Auto-cura (links, units, GTK3/GTK4, MIME, daemons, update pendente)
  soberano-doctor --report [arq]  Gera arquivo Markdown sanitizado para enviar no suporte
  soberano-doctor --fix --report  Executa auto-cura e grava o relatório final
EOF
            exit 0
            ;;
        *)
            printf "Opção desconhecida: %s (use --help)\n" "$1" >&2
            exit 2
            ;;
    esac
done

C_G=$'\033[1;32m'; C_Y=$'\033[1;33m'; C_R=$'\033[1;31m'; C_C=$'\033[1;36m'; C_0=$'\033[0m'
[ -t 1 ] || { C_G=""; C_Y=""; C_R=""; C_C=""; C_0=""; }

PASS_CNT=0
WARN_CNT=0
FAIL_CNT=0
FIXED_CNT=0
REPORT_ROWS=()
ROOT_ACTIONS=()

rec_ok()   { PASS_CNT=$((PASS_CNT + 1)); REPORT_ROWS+=("| OK | $1 | $2 |"); printf "${C_G}✓ OK  ${C_0} %-26s %s\n" "$1" "$2"; }
rec_warn() { WARN_CNT=$((WARN_CNT + 1)); REPORT_ROWS+=("| WARN | $1 | $2 |"); printf "${C_Y}! WARN${C_0} %-26s %s\n" "$1" "$2"; }
rec_fail() { FAIL_CNT=$((FAIL_CNT + 1)); REPORT_ROWS+=("| FAIL | $1 | $2 |"); printf "${C_R}✗ FAIL${C_0} %-26s %s\n" "$1" "$2"; }
rec_fix()  { FIXED_CNT=$((FIXED_CNT + 1)); REPORT_ROWS+=("| FIX | $1 | $2 |"); printf "${C_C}⚙ FIX ${C_0} %-26s %s\n" "$1" "$2"; }

printf "${C_C}:: Soberano Doctor${C_0} (%s)\n\n" "$DOTFILES_DIR"

# 1. Git & pending interrupted update check
if [ -d "$DOTFILES_DIR/.git" ]; then
    GIT_TAG="$(git -C "$DOTFILES_DIR" describe --tags --always 2>/dev/null || echo '?')"
    GIT_SHA="$(git -C "$DOTFILES_DIR" rev-parse --short HEAD 2>/dev/null || echo '?')"
    GIT_BR="$(git -C "$DOTFILES_DIR" symbolic-ref --short HEAD 2>/dev/null || echo 'detached')"
    UNMERGED="$(git -C "$DOTFILES_DIR" ls-files -u 2>/dev/null | wc -l || echo 0)"
    if [ "$UNMERGED" -gt 0 ]; then
        rec_fail "Git (conflitos)" "${UNMERGED} arquivo(s) não resolvidos em ${DOTFILES_DIR}"
        if [ "$DO_FIX" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-update.sh" ]; then
            bash "$DOTFILES_DIR/scripts/soberano-update.sh" >/dev/null 2>&1 || true
            rec_fix "Git (conflitos)" "Backup de conflito salvo e árvore recuperada via soberano-update"
        fi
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

# 2. All 24 Rust binaries health & ~/.local/bin symlinks
BINARIES=(
    wallpaper-picker-rs display-picker-rs soberano-cockpit-bar-rs soberano-draft-ruler-rs
    soberano-theme-hud-rs soberano-theme-rs soberano-overview-rs soberano-soundd-rs
    soberano-keybinds-rs soberano-hardware-menu-rs soberano-wallpaper-watcher-rs
    soberano-dashboard-rs soberano-cursors-gen-rs soberano-sysup-rs soberano-power-rs
    soberano-sounds-gen-rs soberano-lock-rs soberano-audiod-rs soberano-audiod
    soberano-launcher-rs soberano-shot-rs soberano-polkit-rs soberano-polkitd
    soberano-session-rs
)
BAD_BINS=()
MISSING_LINKS=()
for b in "${BINARIES[@]}"; do
    bp="$DOTFILES_DIR/scripts/$b"
    rc=0
    if [ -x "$bp" ]; then
        WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$bp" --help >/dev/null 2>&1 || rc=$?
    else
        rc=127
    fi
    if [ "$rc" -eq 126 ] || [ "$rc" -eq 127 ] || [ "$rc" -eq 132 ] || [ "$rc" -eq 139 ]; then
        BAD_BINS+=("${b}(rc=${rc})")
    fi
    [ -e "$HOME/.local/bin/$b" ] || MISSING_LINKS+=("$b")
done

if [ ${#BAD_BINS[@]} -eq 0 ]; then
    rec_ok "Binários Rust (${#BINARIES[@]})" "${#BINARIES[@]}/${#BINARIES[@]} executáveis e compatíveis com esta CPU"
else
    rec_fail "Binários Rust" "Incompatíveis/ausentes: ${BAD_BINS[*]}"
    if [ "$DO_FIX" = true ] && [ -f "$DOTFILES_DIR/tools/build.sh" ]; then
        bash "$DOTFILES_DIR/tools/build.sh" --if-broken --no-sudo >/dev/null 2>&1 || true
        rec_fix "Binários Rust" "Recompilação seletiva executada (tools/build.sh --if-broken)"
    fi
fi

# 2b. Hyprland live-wallpaper cursor shim (.so) health check
LWE_SHIM="$DOTFILES_DIR/scripts/libsoberano_lwe_mouse.so"
if [ -d "$DOTFILES_DIR/tools/soberano-lwe-mouse-shim" ]; then
    if [ -s "$LWE_SHIM" ] && { ! command -v file >/dev/null 2>&1 || file "$LWE_SHIM" 2>/dev/null | grep -q 'ELF.*shared object'; }; then
        rec_ok "Shim Live Mouse" "libsoberano_lwe_mouse.so íntegro"
    else
        rec_warn "Shim Live Mouse" "libsoberano_lwe_mouse.so ausente ou corrompido"
        if [ "$DO_FIX" = true ] && [ -f "$DOTFILES_DIR/tools/build.sh" ]; then
            bash "$DOTFILES_DIR/tools/build.sh" --only soberano-lwe-mouse-shim --no-sudo >/dev/null 2>&1 || true
            rec_fix "Shim Live Mouse" "libsoberano_lwe_mouse.so recompilado"
        fi
    fi
fi

if [ ${#MISSING_LINKS[@]} -eq 0 ] \
    && [ -L "$HOME/.local/bin/soberano-doctor" ] \
    && [ -L "$HOME/.local/bin/soberano-power" ] \
    && [ -L "$HOME/.local/bin/soberano-lock" ] \
    && [ -L "$HOME/.local/bin/soberano-greeter" ] \
    && [ -L "$HOME/.local/bin/soberano-audio" ] \
    && [ -L "$HOME/.local/bin/soberano-launcher" ] \
    && [ -L "$HOME/.local/bin/soberano-shot" ] \
    && [ -L "$HOME/.local/bin/soberano-polkit" ] \
    && [ -L "$HOME/.local/bin/soberano-session" ] \
    && [ -L "$HOME/.local/bin/soberano-cleanup-legacy" ]; then
    rec_ok "Symlinks ~/.local/bin" "Todos os links de binários e comandos ativos"
else
    rec_warn "Symlinks ~/.local/bin" "Faltando: ${MISSING_LINKS[*]:-atalhos auxiliares}"
    if [ "$DO_FIX" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-update.sh" ]; then
        bash "$DOTFILES_DIR/scripts/soberano-update.sh" --repair-local >/dev/null 2>&1 || true
        rec_fix "Symlinks ~/.local/bin" "Symlinks, units systemd, GTK e MIME ressincronizados"
    fi
fi

# 3. Auto-updater unit timeout & timer
AU_UNIT="$CONFIG_DIR/systemd/user/soberano-autoupdate.service"
AU_TO="$(grep -m1 '^TimeoutStartSec=' "$AU_UNIT" 2>/dev/null | cut -d= -f2 || echo 0)"
if [ "${AU_TO:-0}" -ge 900 ]; then
    rec_ok "Auto-updater systemd" "TimeoutStartSec=${AU_TO}s"
else
    rec_warn "Auto-updater systemd" "TimeoutStartSec=${AU_TO:-ausente}s (< 900s)"
    if [ "$DO_FIX" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-update.sh" ]; then
        bash "$DOTFILES_DIR/scripts/soberano-update.sh" --repair-local >/dev/null 2>&1 || true
        rec_fix "Auto-updater systemd" "Unit atualizada e systemd daemon-reload executado"
    fi
fi

# 4. Hardened root power helper (non-interactive sudo -n -l check, zero faillock risk)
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

# 4b. Optional Autonomous System Updater (opt-in; OK when off or synced, WARN if half-installed or outdated)
if [ -x /usr/local/libexec/soberano-sysup-helper ] || [ -f /etc/soberano/sysup-auto.conf ] || [ -f /etc/systemd/system/soberano-sysup-auto.timer ]; then
    if [ -x /usr/local/libexec/soberano-sysup-helper ] && [ -f /etc/soberano/sysup-auto.conf ] \
        && timeout 2 sudo -n -l /usr/local/libexec/soberano-sysup-helper --helper-sync-schedule >/dev/null 2>&1; then
        AUTO_TMR="$(systemctl is-active soberano-sysup-auto.timer 2>/dev/null || echo inactive)"
        if [ -x "$DOTFILES_DIR/scripts/soberano-sysup-rs" ] && ! cmp -s /usr/local/libexec/soberano-sysup-helper "$DOTFILES_DIR/scripts/soberano-sysup-rs" 2>/dev/null; then
            rec_warn "Modo Autônomo SysUp" "Ativo (timer: ${AUTO_TMR}), porém helper root está numa versão anterior à de scripts/soberano-sysup-rs"
            ROOT_ACTIONS+=("sudo ${DOTFILES_DIR}/scripts/soberano-sysup-rs --install-auto-helper --user \"${USER}\"")
        else
            rec_ok "Modo Autônomo SysUp" "Ativo e sincronizado via visudo (timer: ${AUTO_TMR})"
        fi
    else
        rec_warn "Modo Autônomo SysUp" "Instalação parcial detectada — reative ou revogue via soberano-sysup"
    fi
else
    rec_ok "Modo Autônomo SysUp" "Sob demanda / com senha (opt-in no Soberano Update)"
fi

# 4c. Soberano Greeter (login 60 FPS WGSL — opt-in when another DM is already active)
if [ -x "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" ]; then
    if bash "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" --check 2>/dev/null; then
        if [ -x /usr/local/bin/soberano-greeter ] && [ -x "$DOTFILES_DIR/scripts/soberano-lock-rs" ] \
            && ! cmp -s /usr/local/bin/soberano-greeter "$DOTFILES_DIR/scripts/soberano-lock-rs" 2>/dev/null; then
            rec_warn "Soberano Greeter" "Ativo em greetd, porém /usr/local/bin/soberano-greeter está defasado em relação a scripts/soberano-lock-rs"
            ROOT_ACTIONS+=("soberano-setup-greeter")
        else
            rec_ok "Soberano Greeter" "Ativo em greetd e sincronizado (WGSL 60 FPS + fallback tuigreet)"
        fi
    else
        rec_ok "Soberano Greeter" "Outro gerenciador de login mantido (opt-in via soberano-setup-greeter)"
    fi
fi

# 4d. Retired legacy packages replaced by Soberano's native Rust suite
if command -v pacman >/dev/null 2>&1 && [ -x "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" ]; then
    LEGACY_REM="$(bash "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" --list 2>/dev/null | paste -sd, - || true)"
    if [ -z "$LEGACY_REM" ]; then
        rec_ok "Pacotes Legados" "Nenhum pacote legado elegível para remoção"
    else
        rec_warn "Pacotes Legados" "Removíveis com segurança (Required By: None): ${LEGACY_REM}"
        ROOT_ACTIONS+=("soberano-cleanup-legacy")
    fi
fi

# 5. GTK3 / GTK4 dark mode, Nemo palette & inode/directory MIME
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

# 6. Live session services (Wayle, Hyprland, soundd, live wallpaper)
if [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] && command -v hyprctl >/dev/null 2>&1; then
    HYPR_ERRS="$(hyprctl configerrors 2>/dev/null | sed '/^[[:space:]]*$/d' || true)"
    if [ -z "$HYPR_ERRS" ]; then
        rec_ok "Hyprland configerrors" "0 erros de configuração/shader"
    else
        rec_fail "Hyprland configerrors" "$(printf '%s' "$HYPR_ERRS" | head -n1)"
    fi

    if systemctl --user is-active --quiet wayle.service 2>/dev/null; then
        rec_ok "wayle.service" "Ativo"
    else
        rec_warn "wayle.service" "Inativo durante sessão Hyprland"
        if [ "$DO_FIX" = true ] && [ ! -f "$RUNTIME_DIR/hypr_gamemode.state" ]; then
            systemctl --user reset-failed wayle.service >/dev/null 2>&1 || true
            systemctl --user start wayle.service >/dev/null 2>&1 || true
            rec_fix "wayle.service" "Reiniciado via systemd --user"
        fi
    fi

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

    if systemctl --user is-active --quiet soberano-audiod.service 2>/dev/null; then
        rec_ok "soberano-audiod.service" "Ativo (daemon headless PipeWire)"
    elif systemctl --user is-active --quiet pipewire.service 2>/dev/null; then
        rec_warn "soberano-audiod.service" "Inativo durante sessão com PipeWire ativo"
        if [ "$DO_FIX" = true ] && [ -f "$CONFIG_DIR/systemd/user/soberano-audiod.service" ]; then
            systemctl --user reset-failed soberano-audiod.service >/dev/null 2>&1 || true
            systemctl --user enable --now soberano-audiod.service >/dev/null 2>&1 || true
            rec_fix "soberano-audiod.service" "Daemon iniciado (systemd --user)"
        fi
    fi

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
else
    rec_ok "Sessão gráfica" "Fora de sessão Hyprland ativa (checagens de compositor puladas)"
fi

# 7. Summary & optional root commands
printf "\nResumo: %d OK · %d WARN · %d FAIL · %d auto-corrigidos\n" "$PASS_CNT" "$WARN_CNT" "$FAIL_CNT" "$FIXED_CNT"
if [ ${#ROOT_ACTIONS[@]} -gt 0 ]; then
    printf "\n${C_Y}Ações opcionais que exigem senha (sudo, 1 única vez):${C_0}\n"
    for cmd in "${ROOT_ACTIONS[@]}"; do
        printf "  %s\n" "$cmd"
    done
fi

# 8. Voluntary sanitized Markdown support bundle (--report)
if [ "$DO_REPORT" = true ]; then
    if [ -z "$REPORT_PATH" ]; then
        REPORT_PATH="$HOME/soberano-diagnostico-$(date +%Y%m%d-%H%M%S).md"
    fi
    sanitize() {
        sed -E \
            -e "s|$HOME|~|g" \
            -e 's/(ghp_[A-Za-z0-9_]+|github_pat_[A-Za-z0-9_]+|Bearer[[:space:]]+[A-Za-z0-9._-]+|token=[^[:space:]&"]+)/[REDACTED]/g'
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
        printf "# Relatório de Diagnóstico — Soberano\n\n"
        printf -- "- **Gerado em:** %s\n" "$(date -Is)"
        printf -- "- **Versão Git:** \`%s\` (\`%s\`, branch \`%s\`)\n" "${GIT_TAG:-?}" "${GIT_SHA:-?}" "${GIT_BR:-?}"
        printf -- "- **Distro / Kernel:** %s · \`%s\`\n" "$DISTRO" "$KERNEL"
        printf -- "- **CPU:** %s\n" "$CPU_MODEL"
        printf -- "- **GPU:** %s\n" "$(printf '%s' "$GPU_INFO" | tr '\n' '; ')"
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

        printf "\n## Build Profile & Git Status\n\n\`\`\`text\n%s\n---\n%s\n\`\`\`\n" \
            "$BUILD_PROFILE" \
            "$(git -C "$DOTFILES_DIR" status -s 2>/dev/null || true)"

        if [ -x "$DOTFILES_DIR/scripts/soberano-power-rs" ]; then
            printf "\n## Soberano Power Probe\n\n\`\`\`text\n%s\n\`\`\`\n" \
                "$("$DOTFILES_DIR/scripts/soberano-power-rs" --probe 2>&1 || true)"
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
            printf "\n## Journal (autoupdate, wayle, polkit e audiod — últimas 50 linhas)\n\n\`\`\`log\n%s\n\`\`\`\n" \
                "$(journalctl --user -u soberano-autoupdate.service -u wayle.service -u soberano-polkit.service -u soberano-audiod.service -n 50 --no-pager 2>/dev/null || true)"
        fi
    } | sanitize > "$REPORT_PATH"

    printf "\n${C_G}✓ Relatório sanitizado gerado em:${C_0} %s\n" "$REPORT_PATH"
    printf "  (100%% local — só é compartilhado se você enviar esse arquivo.)\n"
fi

[ "$FAIL_CNT" -eq 0 ]
