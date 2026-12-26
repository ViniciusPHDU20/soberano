#!/usr/bin/env bash
# ==============================================================================
# Soberano Steam — Opt-In Feature Manager (Option A: Intelligent Zero-Annoyance)
#
# Persists user choice in ~/.config/soberano/features.conf:
#   SOBERANO_STEAM=enabled   -> links ~/.local/bin/soberano-steam{,-rs}, writes .desktop
#   SOBERANO_STEAM=disabled  -> removes menu entry & bin symlinks; NEVER prompts again
#
# Commands:
#   status       Print enabled | disabled | unset (exit 0 / 1 / 2)
#   is-enabled   Exit 0 if enabled, 1 otherwise
#   has-steam    Exit 0 if Steam client or Steam library is present on host
#   enable       Persist SOBERANO_STEAM=enabled and apply desktop/bin links
#   disable      Persist SOBERANO_STEAM=disabled and clean desktop/bin links
#   apply        Idempotently reconcile desktop/bin links with current state
#   prompt-once  Ask ONCE (interactive) or auto-decide ONCE (autonomous) if unset
# ==============================================================================
set -euo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_PATH")" && pwd)"
DOTFILES_DIR="${DOTFILES_DIR:-$(cd "$SCRIPT_DIR/.." && pwd)}"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
FEATURES_CONF="$CONFIG_DIR/soberano/features.conf"
DESKTOP_FILE="$HOME/.local/share/applications/soberano-steam.desktop"

get_status() {
    if [ -f "$FEATURES_CONF" ]; then
        local val
        val="$(grep -m1 '^SOBERANO_STEAM=' "$FEATURES_CONF" 2>/dev/null | cut -d= -f2 | tr -d '[:space:]"' || true)"
        case "$val" in
            enabled|true|1|on)   printf 'enabled\n'; return 0 ;;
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
        grep -v '^SOBERANO_STEAM=' "$FEATURES_CONF" > "$tmp" 2>/dev/null || true
    else
        cat > "$tmp" << 'EOF'
# Soberano Optional Features — managed by install.sh, soberano-update & Soberano Themes
EOF
    fi
    printf 'SOBERANO_STEAM=%s\n' "$val" >> "$tmp"
    chmod 0644 "$tmp" 2>/dev/null || true
    mv -f "$tmp" "$FEATURES_CONF"
}

has_steam() {
    if command -v steam >/dev/null 2>&1; then
        return 0
    fi
    for d in \
        "$HOME/.local/share/Steam/steamapps" \
        "$HOME/.local/share/Steam" \
        "$HOME/.steam/steam" \
        "$HOME/.var/app/com.valvesoftware.Steam"; do
        if [ -d "$d" ]; then
            return 0
        fi
    done
    return 1
}

apply_state() {
    local st
    st="$(get_status || true)"
    if [ "$st" = "enabled" ]; then
        mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
        if [ -x "$DOTFILES_DIR/scripts/soberano-steam-rs" ]; then
            ln -sfn "$DOTFILES_DIR/scripts/soberano-steam-rs" "$HOME/.local/bin/soberano-steam-rs"
            ln -sfn "$DOTFILES_DIR/scripts/soberano-steam-rs" "$HOME/.local/bin/soberano-steam"
        fi
        local tmp_d
        tmp_d="$(mktemp "$HOME/.local/share/applications/.soberano-steam.desktop.XXXXXX")"
        cat > "$tmp_d" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Steam
GenericName=Cliente Steam Nativo em Rust
Comment=Biblioteca, Loja Steam completa, CDN paralelo e Proton sob demanda (0% Chromium/CEF)
Exec=${DOTFILES_DIR}/scripts/soberano-steam-rs
Icon=steam
Terminal=false
Categories=Game;
Keywords=steam;games;jogos;proton;loja;cdn;soberano;
StartupWMClass=org.soberano.Steam
DESKTOP_EOF
        chmod 0644 "$tmp_d" 2>/dev/null || true
        mv -f "$tmp_d" "$DESKTOP_FILE"
    else
        rm -f "$DESKTOP_FILE" "$HOME/.local/bin/soberano-steam" "$HOME/.local/bin/soberano-steam-rs" 2>/dev/null || true
    fi
}

notify_once() {
    local title="$1" body="$2"
    if command -v notify-send >/dev/null 2>&1 \
        && [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
        notify-send -a "Soberano" -u normal "$title" "$body" 2>/dev/null || true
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

    local steam_found=false
    if has_steam; then
        steam_found=true
    fi

    if [ "${SOBERANO_NONINTERACTIVE:-0}" != "1" ] && [ -t 0 ] && [ -t 1 ]; then
        local msg
        if [ "$steam_found" = true ]; then
            msg="Soberano Steam (opcional): cliente Linux nativo em Rust + GTK4 (0% Chromium, ~130 MB vs ~800 MB da Steam oficial, loja completa, CDN paralelo e 8 materiais Matugen).\n\nSteam detectada nesta máquina. Deseja ativar o Soberano Steam no menu?\n\n(Você NÃO será perguntado novamente; alterável a qualquer hora no Soberano Themes -> aba Steam.)"
        else
            msg="Soberano Steam (opcional): cliente Linux nativo em Rust + GTK4 (0% Chromium, loja completa, CDN paralelo e 8 materiais Matugen).\n\nSteam não foi detectada nesta máquina. Deseja ativar o Soberano Steam no menu mesmo assim?\n\n(Você NÃO será perguntado novamente; alterável a qualquer hora no Soberano Themes -> aba Steam.)"
        fi

        local choose_enable=false
        if command -v dialog >/dev/null 2>&1; then
            local dlg_args=(--title "Soberano Steam (Módulo Opcional)" --yesno "$(printf '%b' "$msg")" 14 74)
            if [ "$steam_found" = false ]; then
                dlg_args=(--defaultno "${dlg_args[@]}")
            fi
            if dialog "${dlg_args[@]}" </dev/tty >/dev/tty 2>&1; then
                choose_enable=true
            fi
        else
            printf '\n:: %b\n\n' "$msg"
            local ans=""
            if [ "$steam_found" = true ]; then
                read -r -p "Ativar Soberano Steam no menu? [S/n]: " ans || ans=""
                case "${ans,,}" in
                    ""|s|sim|y|yes) choose_enable=true ;;
                esac
            else
                read -r -p "Ativar Soberano Steam no menu? [s/N]: " ans || ans=""
                case "${ans,,}" in
                    s|sim|y|yes) choose_enable=true ;;
                esac
            fi
        fi

        if [ "$choose_enable" = true ]; then
            set_status enabled
            apply_state
            printf '✓ Soberano Steam ativado no menu (~/.config/soberano/features.conf).\n'
        else
            set_status disabled
            apply_state
            printf '• Soberano Steam desativado (salvo em features.conf — não perguntaremos novamente).\n'
        fi
    else
        # Autonomous / non-interactive mode: enable automatically ONLY when Steam is present;
        # silently persist disabled when Steam is absent (zero noise, zero future prompts).
        if [ "$steam_found" = true ]; then
            set_status enabled
            apply_state
            notify_once "Soberano Steam Ativado" \
                "Detectamos Steam instalada e ativamos o Soberano Steam (0% CEF) no seu menu. Para desativar, abra Soberano Themes -> aba Steam."
        else
            set_status disabled
            apply_state
        fi
    fi
}

case "${1:-status}" in
    status)
        get_status
        ;;
    is-enabled)
        [ "$(get_status || true)" = "enabled" ]
        ;;
    has-steam)
        has_steam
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
        sed -n '2,15p' "$SCRIPT_PATH"
        ;;
    *)
        printf 'Uso: %s {status|is-enabled|has-steam|enable|disable|apply|prompt-once}\n' "$(basename "$SCRIPT_PATH")" >&2
        exit 2
        ;;
esac
