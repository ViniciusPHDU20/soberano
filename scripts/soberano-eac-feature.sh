#!/usr/bin/env bash
# ==============================================================================
# Soberano EAC Sandbox — Opt-In Feature Manager (Default: disabled, Zero-Annoyance)
#
# Persists user choice in ~/.config/soberano/features.conf:
#   SOBERANO_EAC_SANDBOX=enabled   -> links ~/.local/bin/soberano-eac-{sandbox,helper}, writes .desktop & icon
#   SOBERANO_EAC_SANDBOX=disabled  -> removes menu entry & bin symlinks; NEVER prompts again
#
# Unlike core desktop tools or Soberano Steam, this module ALWAYS defaults to
# disabled in non-interactive / autonomous / background modes (0 MB runtime,
# zero menu clutter, zero /etc or /usr/local touches unless the user opts in).
#
# Commands:
#   status       Print enabled | disabled | unset (exit 0 / 1 / 2)
#   is-enabled   Exit 0 if enabled, 1 otherwise
#   enable       Persist SOBERANO_EAC_SANDBOX=enabled and apply desktop/bin links
#   disable      Persist SOBERANO_EAC_SANDBOX=disabled and clean desktop/bin links
#   apply        Idempotently reconcile desktop/bin links with current state
#   prompt-once  Ask ONCE (interactive, default No) or persist disabled (non-interactive)
# ==============================================================================
set -euo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_PATH")" && pwd)"
DOTFILES_DIR="${DOTFILES_DIR:-$(cd "$SCRIPT_DIR/.." && pwd)}"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
FEATURES_CONF="$CONFIG_DIR/soberano/features.conf"
DESKTOP_FILE="$HOME/.local/share/applications/soberano-eac-sandbox.desktop"
ICON_SRC="$DOTFILES_DIR/tools/soberano-eac-sandbox/assets/soberano-eac-sandbox.svg"
ICON_DST="$HOME/.local/share/icons/hicolor/scalable/apps/soberano-eac-sandbox.svg"

get_status() {
    if [ -f "$FEATURES_CONF" ]; then
        local val
        val="$(grep -m1 '^SOBERANO_EAC_SANDBOX=' "$FEATURES_CONF" 2>/dev/null | cut -d= -f2 | tr -d '[:space:]"' || true)"
        case "$val" in
            enabled|true|1|on)    printf 'enabled\n'; return 0 ;;
            disabled|false|0|off) printf 'disabled\n'; return 1 ;;
        esac
    fi
    printf 'unset\n'
    return 2
}

set_status() {
    local val="$1"
    mkdir -p "$CONFIG_DIR/soberano"
    local tmp
    tmp="$(mktemp "$CONFIG_DIR/soberano/.features.conf.XXXXXX")"
    if [ -f "$FEATURES_CONF" ]; then
        grep -v '^SOBERANO_EAC_SANDBOX=' "$FEATURES_CONF" > "$tmp" 2>/dev/null || true
    else
        cat > "$tmp" << 'EOF'
# Soberano Optional Features — managed by install.sh, soberano-update & Soberano Themes
EOF
    fi
    printf 'SOBERANO_EAC_SANDBOX=%s\n' "$val" >> "$tmp"
    chmod 0644 "$tmp" 2>/dev/null || true
    mv -f "$tmp" "$FEATURES_CONF"
}

apply_state() {
    local st
    st="$(get_status || true)"
    if [ "$st" = "enabled" ]; then
        mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
        if [ -x "$DOTFILES_DIR/scripts/soberano-eac-sandbox" ]; then
            ln -sfn "$DOTFILES_DIR/scripts/soberano-eac-sandbox" "$HOME/.local/bin/soberano-eac-sandbox"
        fi
        if [ -x "$DOTFILES_DIR/scripts/soberano-eac-helper" ]; then
            ln -sfn "$DOTFILES_DIR/scripts/soberano-eac-helper" "$HOME/.local/bin/soberano-eac-helper"
        fi
        if [ -f "$ICON_SRC" ]; then
            mkdir -p "$(dirname "$ICON_DST")"
            cp -f "$ICON_SRC" "$ICON_DST" 2>/dev/null || true
        fi
        local tmp_d
        tmp_d="$(mktemp "$HOME/.local/share/applications/.soberano-eac-sandbox.desktop.XXXXXX")"
        cat > "$tmp_d" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano EAC Sandbox
GenericName=Sandbox Isolada Epic Games & EAC Linux v2
Comment=Ambiente isolado dedicado para Epic Games Launcher AppImage e Easy Anti-Cheat Linux v2 (100% separado do desktop e da Steam)
Exec=${DOTFILES_DIR}/scripts/soberano-eac-sandbox
Icon=soberano-eac-sandbox
Terminal=false
Categories=Game;Utility;System;
Keywords=epic;fortnite;eac;anticheat;sandbox;cachyos;soberano;
StartupWMClass=org.soberano.eac-sandbox
DESKTOP_EOF
        chmod 0644 "$tmp_d" 2>/dev/null || true
        mv -f "$tmp_d" "$DESKTOP_FILE"
        if command -v update-desktop-database >/dev/null 2>&1; then
            update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
        fi
    else
        rm -f "$DESKTOP_FILE" \
              "$HOME/.local/bin/soberano-eac-sandbox" \
              "$HOME/.local/bin/soberano-eac-helper" 2>/dev/null || true
    fi
}

prompt_once() {
    local st
    st="$(get_status || true)"
    # Strictly respect any previous choice — NEVER ask again!
    if [ "$st" = "enabled" ] || [ "$st" = "disabled" ]; then
        apply_state
        return 0
    fi

    if [ "${SOBERANO_NONINTERACTIVE:-0}" != "1" ] && [ -t 0 ] && [ -t 1 ]; then
        local msg
        msg="Soberano EAC Sandbox (módulo opcional separado): ambiente isolado dedicado para jogar jogos da Epic Games AppImage com Easy Anti-Cheat Linux v2 (ex.: Fortnite) em usuário sem privilégios, mantendo /home, SSH e discos invisíveis.\n\nTotalmente opcional e separado do desktop principal e da Steam.\nDeseja ativar o Soberano EAC Sandbox no menu?\n\n(Padrão: Não — salvo em features.conf; você NÃO será perguntado novamente. Alterável depois via: soberano-eac-feature enable)"

        local choose_enable=false
        if command -v dialog >/dev/null 2>&1; then
            if dialog --defaultno --title "Soberano EAC Sandbox (Módulo Opcional)" \
                --yesno "$(printf '%b' "$msg")" 15 76 </dev/tty >/dev/tty 2>&1; then
                choose_enable=true
            fi
        else
            printf '\n:: %b\n\n' "$msg"
            local ans=""
            read -r -p "Ativar Soberano EAC Sandbox no menu? [s/N]: " ans || ans=""
            case "${ans,,}" in
                s|sim|y|yes) choose_enable=true ;;
            esac
        fi

        if [ "$choose_enable" = true ]; then
            set_status enabled
            apply_state
            printf '✓ Soberano EAC Sandbox ativado no menu (~/.config/soberano/features.conf).\n'
        else
            set_status disabled
            apply_state
            printf '• Soberano EAC Sandbox desativado (salvo em features.conf — não perguntaremos novamente).\n'
        fi
    else
        # Autonomous / background / non-interactive mode: ALWAYS persist disabled silently
        # so zero unwanted icons appear and the user is never nagged on future updates.
        set_status disabled
        apply_state
    fi
}

case "${1:-status}" in
    status)
        get_status
        ;;
    is-enabled)
        [ "$(get_status || true)" = "enabled" ]
        ;;
    enable)
        set_status enabled
        apply_state
        ;;
    disable)
        set_status disabled
        apply_state
        ;;
    apply)
        apply_state
        ;;
    prompt-once)
        prompt_once
        ;;
    -h|--help)
        sed -n '2,19p' "$SCRIPT_PATH"
        ;;
    *)
        printf 'Uso: %s {status|is-enabled|enable|disable|apply|prompt-once}\n' "$(basename "$SCRIPT_PATH")" >&2
        exit 2
        ;;
esac
