#!/usr/bin/env bash
# ==============================================================================
# Soberano Greeter Setup, Safe DM/Lockscreen Migration & Cache Sync
# Configures greetd to launch soberano-greeter (60 FPS WGSL lockscreen engine)
# inside an isolated Hyprland greeter session with guaranteed automatic fallback
# to tuigreet/agreety if the compositor or GPU fails to initialize.
#
# Safety invariants:
#   - NEVER disables or removes an existing Display Manager until greetd,
#     /usr/local/bin/soberano-greeter (--check OK), /etc/greetd/config.toml and
#     `systemctl enable greetd.service` are verified healthy.
#   - Rolls back to the previous Display Manager automatically if enabling
#     greetd fails.
#   - Never removes a package that still has reverse dependencies (Required By != None).
#   - Never removes greetd-tuigreet (kept as emergency fallback).
#   - Never switches another DM silently in --non-interactive / headless mode.
# ==============================================================================
set -euo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
DOTFILES_DIR="${SOBERANO_DOTFILES:-$HOME/dotfiles}"
CACHE_SRC="${XDG_CACHE_HOME:-$HOME/.cache}"
CONFIG_SRC="${XDG_CONFIG_HOME:-$HOME/.config}"
DATA_SRC="${XDG_DATA_HOME:-$HOME/.local/share}"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/soberano"
GREETER_OPTOUT_MARKER="$STATE_DIR/greeter-optout"
GREETER_SETUP_HASH_FILE="/var/cache/soberano-greeter/soberano-greeter-setup.sha256"
GREETER_CACHE="/var/cache/soberano-greeter"
LOCK_BIN="$DOTFILES_DIR/scripts/soberano-lock-rs"

MODE="install"
NON_INTERACTIVE=false
REPLACE_DM=false
REMOVE_OLD_DM=false

for arg in "$@"; do
    case "$arg" in
        --sync-only)                  MODE="sync" ;;
        --check)                      MODE="check" ;;
        --install-bigpicture-session) MODE="bigpicture-session" ;;
        --interactive-migrate)        MODE="migrate" ;;
        --non-interactive)            NON_INTERACTIVE=true ;;
        --replace-dm)                 REPLACE_DM=true ;;
        --remove-old-dm)              REPLACE_DM=true; REMOVE_OLD_DM=true ;;
        -h|--help)
            cat <<'EOF'
Uso: soberano-setup-greeter.sh [opções]
  (padrão)                      Instala/atualiza Soberano Greeter (pergunta antes se houver outro DM ativo)
  --interactive-migrate         Detecta DM/bloqueio antigo (SDDM/GDM/LightDM/Ly/tuigreet/hyprlock) e pergunta se deseja manter, substituir ou substituir + remover
  --replace-dm                  Substitui DM concorrente habilitado (mantendo o pacote antigo como reserva)
  --remove-old-dm               Substitui DM concorrente e remove o pacote antigo se não tiver dependentes
  --non-interactive             Não faz prompts (nunca sobrescreve outro DM em modo headless)
  --install-bigpicture-session  Instala/atualiza apenas a sessão dedicada Soberano Big Picture em /usr/share/wayland-sessions/ sem alterar o greeter atual
  --sync-only                   Apenas sincroniza tema, paleta Matugen, wallpaper e config de bloqueio no cache
  --check                       Sai com código 0 se /etc/greetd/config.toml já usa soberano-greeter-run
EOF
            exit 0
            ;;
    esac
done

install_bigpicture_session_files() {
    local sess_bin="$DOTFILES_DIR/scripts/soberano-bigpicture-session"
    local sess_desktop="$DOTFILES_DIR/config/wayland-sessions/soberano-bigpicture.desktop"
    if [ ! -f "$sess_bin" ] || [ ! -f "$sess_desktop" ]; then
        echo "Erro: arquivos da sessão dedicada Big Picture ausentes em $DOTFILES_DIR." >&2
        return 1
    fi
    sudo install -Dm755 -o root -g root "$sess_bin" /usr/local/bin/soberano-bigpicture-session
    sudo install -Dm644 -o root -g root "$sess_desktop" /usr/share/wayland-sessions/soberano-bigpicture.desktop
}

if [ "$MODE" = "bigpicture-session" ]; then
    install_bigpicture_session_files
    echo "✓ Sessão dedicada Soberano Big Picture instalada/atualizada em /usr/share/wayland-sessions/soberano-bigpicture.desktop"
    echo "  (Seu gerenciador de login atual foi mantido sem alterações.)"
    exit 0
fi

greeter_is_active() {
    [ -x /usr/local/bin/soberano-greeter ] \
        && [ -x /usr/local/libexec/soberano-greeter-run ] \
        && [ -f /etc/greetd/config.toml ] \
        && grep -q 'soberano-greeter-run' /etc/greetd/config.toml 2>/dev/null \
        && systemctl is-enabled --quiet greetd.service 2>/dev/null
}

if [ "$MODE" = "check" ]; then
    greeter_is_active
    exit $?
fi

detect_existing_dm() {
    local dm=""
    if systemctl is-enabled display-manager.service >/dev/null 2>&1; then
        dm="$(basename "$(systemctl show -p Id --value display-manager.service 2>/dev/null || echo '')" .service)"
    fi
    if [ -z "$dm" ] || [ "$dm" = "display-manager" ]; then
        for cand in sddm gdm lightdm lxdm ly ly@tty1 greetd; do
            if systemctl is-enabled "${cand}.service" >/dev/null 2>&1 \
                || systemctl is-active "${cand}.service" >/dev/null 2>&1; then
                dm="$cand"
                break
            fi
        done
    fi
    printf '%s' "$dm"
}

dm_package_name() {
    case "$1" in
        sddm)       echo "sddm" ;;
        gdm)        echo "gdm" ;;
        lightdm)    echo "lightdm" ;;
        lxdm)       echo "lxdm" ;;
        ly|ly@tty1) echo "ly" ;;
        *)          echo "" ;;
    esac
}

pkg_is_unneeded() {
    local pkg="$1"
    [ -n "$pkg" ] || return 1
    command -v pacman >/dev/null 2>&1 || return 1
    pacman -Qq "$pkg" >/dev/null 2>&1 || return 1
    local req
    req=$(LC_ALL=C pacman -Qi "$pkg" 2>/dev/null | awk -F': ' '/^Required By/{print $2; exit}')
    [ -z "$req" ] || [ "$req" = "None" ]
}

detect_legacy_lockscreens() {
    local found=()
    command -v pacman >/dev/null 2>&1 || return 0
    for p in hyprlock swaylock swaylock-effects; do
        if pacman -Qq "$p" >/dev/null 2>&1; then
            found+=("$p")
        fi
    done
    if [ ${#found[@]} -gt 0 ]; then
        printf '%s\n' "${found[@]}"
    fi
    return 0
}

sync_cache() {
    [ -d "$GREETER_CACHE" ] || return 0
    [ -w "$GREETER_CACHE" ] || return 0

    mkdir -p "$GREETER_CACHE/wayle" "$GREETER_CACHE/soberano-lock" 2>/dev/null || true

    local f
    for f in \
        soberano_active_theme.txt \
        soberano_active_ext_theme.txt \
        soberano_active_theme_ui.toml \
        soberano_active_font.txt \
        soberano_matugen_light.txt \
        soberano_active_variant.txt
    do
        if [ -f "$CACHE_SRC/$f" ]; then
            cp -f "$CACHE_SRC/$f" "$GREETER_CACHE/$f" 2>/dev/null || true
        else
            rm -f "$GREETER_CACHE/$f" 2>/dev/null || true
        fi
    done

    if [ ! -f "$GREETER_CACHE/soberano_active_theme.txt" ]; then
        printf '%s\n' "${CHOSEN_THEME:-1}" > "$GREETER_CACHE/soberano_active_theme.txt" 2>/dev/null || true
    fi

    if [ -f "$CACHE_SRC/wayle/matugen-colors.json" ]; then
        cp -f "$CACHE_SRC/wayle/matugen-colors.json" "$GREETER_CACHE/wayle/matugen-colors.json" 2>/dev/null || true
    fi

    # Mirror independent lockscreen settings (theme override, GPU ambient, FPS, audio)
    if [ -f "$CONFIG_SRC/soberano-lock/config.toml" ]; then
        cp -f "$CONFIG_SRC/soberano-lock/config.toml" "$GREETER_CACHE/soberano-lock/config.toml" 2>/dev/null || true
    fi

    # Mirror active external Store theme lock.toml/theme.toml when present
    local slug ext_slug="" lock_slug=""
    [ -f "$CACHE_SRC/soberano_active_ext_theme.txt" ] && ext_slug="$(tr -d '\r\n' < "$CACHE_SRC/soberano_active_ext_theme.txt" 2>/dev/null || true)"
    [ -f "$CONFIG_SRC/soberano-lock/config.toml" ] && lock_slug="$(awk -F'=' '/^theme[[:space:]]*=/{gsub(/[[:space:]"'\'']/,"",$2); print $2; exit}' "$CONFIG_SRC/soberano-lock/config.toml" 2>/dev/null || true)"
    for slug in "$ext_slug" "$lock_slug"; do
        [ -n "$slug" ] || continue
        [ "$slug" = "auto" ] && continue
        [[ "$slug" =~ ^[0-9]+$ ]] && continue
        if [ -d "$DATA_SRC/soberano/themes/$slug" ]; then
            mkdir -p "$GREETER_CACHE/soberano/themes/$slug" 2>/dev/null || true
            for tf in lock.toml theme.toml; do
                [ -f "$DATA_SRC/soberano/themes/$slug/$tf" ] \
                    && cp -f "$DATA_SRC/soberano/themes/$slug/$tf" "$GREETER_CACHE/soberano/themes/$slug/$tf" 2>/dev/null || true
            done
        fi
    done

    if [ -f "$CACHE_SRC/soberano_wallpaper.txt" ]; then
        local wp_src
        wp_src="$(tr -d '\r\n' < "$CACHE_SRC/soberano_wallpaper.txt")"
        if [ -f "$wp_src" ]; then
            local wp_ext="${wp_src##*.}"
            [ -n "$wp_ext" ] || wp_ext="webp"
            if cp -f "$wp_src" "$GREETER_CACHE/wallpaper.${wp_ext}" 2>/dev/null; then
                printf '%s/wallpaper.%s\n' "$GREETER_CACHE" "$wp_ext" > "$GREETER_CACHE/soberano_wallpaper.txt" 2>/dev/null || true
            fi
        fi
    fi

    printf '%s\n' "$USER" > "$GREETER_CACHE/last_user.txt" 2>/dev/null || true
}

if [ "$MODE" = "sync" ]; then
    sync_cache
    exit 0
fi

if [ ! -x "$LOCK_BIN" ]; then
    echo "Erro: binário $LOCK_BIN não encontrado ou sem permissão de execução." >&2
    exit 1
fi

# Verify lockscreen binary passes its own health check before touching system login config
if ! WAYLAND_DISPLAY="" DISPLAY="" timeout 3 "$LOCK_BIN" --check >/dev/null 2>&1; then
    echo "Erro: $LOCK_BIN --check falhou; abortando alteração na tela de login por segurança." >&2
    exit 1
fi

EXISTING_DM="$(detect_existing_dm)"
COMPETING_DM=""
if [ -n "$EXISTING_DM" ] && [ "$EXISTING_DM" != "greetd" ]; then
    COMPETING_DM="$EXISTING_DM"
fi

mapfile -t LEGACY_LOCKS < <(detect_legacy_lockscreens)

is_interactive_tty() {
    [ "${SOBERANO_GREETER_FORCE_TTY:-0}" = "1" ] && return 0
    [ -t 0 ] && [ -t 1 ]
}

offer_legacy_lock_cleanup() {
    [ "${SOBERANO_SKIP_LEGACY_LOCK_PROMPT:-0}" = "1" ] && return 0
    local valid_locks=() p
    for p in "${LEGACY_LOCKS[@]}"; do
        [ -n "$p" ] && valid_locks+=("$p")
    done
    [ ${#valid_locks[@]} -gt 0 ] || return 0
    [ "$NON_INTERACTIVE" = true ] && return 0
    is_interactive_tty || return 0
    printf '\n:: Tela de bloqueio antiga detectada: %s\n' "${valid_locks[*]}"
    printf '   O Soberano já usa `soberano-lock-rs` (60 FPS WGSL, 23 arquiteturas) no lugar.\n'
    printf '   Deseja remover %s agora (ou manter instalado)? [s/N] ' "${valid_locks[*]}"
    local ans=""
    read -r ans || true
    case "${ans:-}" in
        s|S|y|Y)
            local to_rm=()
            for p in "${valid_locks[@]}"; do
                if pkg_is_unneeded "$p"; then
                    to_rm+=("$p")
                else
                    echo "   ! Mantendo '$p' porque outro pacote instalado ainda depende dele."
                fi
            done
            if [ ${#to_rm[@]} -gt 0 ]; then
                sudo pacman -R --noconfirm "${to_rm[@]}" \
                    && echo "✓ Tela de bloqueio antiga removida com segurança (${to_rm[*]})." \
                    || echo "! Falha ao remover ${to_rm[*]}; mantida sem afetar o sistema."
            fi
            ;;
        *)
            echo "✓ Tela de bloqueio antiga mantida (o Soberano continuará usando soberano-lock-rs)."
            ;;
    esac
}

# Interactive migration decision when another login screen (SDDM/GDM/LightDM/Ly/tuigreet) is active
if [ "$MODE" = "migrate" ]; then
    if greeter_is_active && [ -z "$COMPETING_DM" ]; then
        sync_cache
        offer_legacy_lock_cleanup
        exit 0
    fi
    if [ "$NON_INTERACTIVE" = true ] || ! is_interactive_tty; then
        sync_cache
        exit 0
    fi
fi

if [ "$NON_INTERACTIVE" = true ]; then
    if [ -n "$COMPETING_DM" ] && [ "$REPLACE_DM" != true ]; then
        echo ":: Display manager '${COMPETING_DM}' detectado em modo não-interativo — mantido intocado por segurança."
        echo "   Para migrar com escolha (manter/substituir/remover), execute: soberano-setup-greeter"
        sync_cache
        exit 0
    fi
elif [ "$REPLACE_DM" != true ] && { [ -n "$COMPETING_DM" ] || [ "$MODE" = "migrate" ]; }; then
    if is_interactive_tty; then
        current_label="${COMPETING_DM:-Nenhum (TTY)}"
        if [ "$EXISTING_DM" = "greetd" ] && ! greeter_is_active; then
            current_label="greetd + tuigreet (login texto antigo)"
        fi
        printf '\n========================================================================\n'
        printf '  Soberano — Migração Segura da Tela de Login (Soberano Greeter)\n'
        printf '========================================================================\n'
        printf '  Tela de login atual detectada: %s\n' "$current_label"
        printf '  Nova tela disponível:          Soberano Greeter (60 FPS WGSL + fallback tuigreet)\n\n'
        printf '  [1] Manter a tela de login atual (%s) — não alterar nada\n' "$current_label"
        printf '  [2] Substituir pelo Soberano Greeter (mantém o antigo instalado como reserva)\n'
        if [ -n "$COMPETING_DM" ]; then
            printf '  [3] Substituir pelo Soberano Greeter E remover o pacote antigo (%s)\n' "$COMPETING_DM"
        fi
        printf '\nEscolha uma opção [1/2%s] (padrão: 1): ' "$([ -n "$COMPETING_DM" ] && echo '/3' || true)"
        choice=""
        read -r choice || true
        case "${choice:-1}" in
            2)
                REPLACE_DM=true
                REMOVE_OLD_DM=false
                ;;
            3)
                if [ -n "$COMPETING_DM" ]; then
                    REPLACE_DM=true
                    REMOVE_OLD_DM=true
                else
                    REPLACE_DM=true
                    REMOVE_OLD_DM=false
                fi
                ;;
            *)
                echo "✓ Tela de login atual (${current_label}) mantida sem alterações."
                # Escolha explícita de manter outro DM: o updater automático respeita
                # este opt-out e não tenta migrar silenciosamente nas próximas execuções.
                mkdir -p "$STATE_DIR" 2>/dev/null || true
                printf 'kept=%s\nat=%s\n' "${COMPETING_DM:-$EXISTING_DM}" "$(date -Is)" > "$GREETER_OPTOUT_MARKER" 2>/dev/null || true
                offer_legacy_lock_cleanup
                exit 0
                ;;
        esac
    else
        echo ":: Display manager '${COMPETING_DM}' detectado sem terminal interativo — mantido sem alterações."
        exit 0
    fi
fi

# Detect user's keyboard layout so passwords work properly on ABNT2/international layouts at login
detect_kb_layout() {
    local kb=""
    if command -v hyprctl >/dev/null 2>&1 && [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
        kb="$(hyprctl getoption input:kb_layout 2>/dev/null | awk '/str:/{print $2; exit}' || true)"
    fi
    if [ -z "$kb" ] && command -v localectl >/dev/null 2>&1; then
        kb="$(localectl status 2>/dev/null | awk -F': ' '/X11 Layout:/{print $2; exit}' | tr -d ' ' || true)"
    fi
    if [ -z "$kb" ] && [ -f /etc/vconsole.conf ]; then
        local km
        km="$(awk -F'=' '/^KEYMAP=/{gsub(/"/,"",$2); print $2; exit}' /etc/vconsole.conf 2>/dev/null || true)"
        case "$km" in
            br-abnt2*|br*) kb="br" ;;
            pt-latin1*|pt*) kb="pt" ;;
            es*) kb="es" ;;
            de*) kb="de" ;;
            fr*) kb="fr" ;;
        esac
    fi
    printf '%s' "${kb:-us}"
}

HYPR_LAUNCH_BIN="Hyprland"
command -v start-hyprland >/dev/null 2>&1 && HYPR_LAUNCH_BIN="start-hyprland"
KB_LAYOUT="$(detect_kb_layout)"

echo ":: Instalando/verificando greetd e fallback tuigreet antes de qualquer troca..."
if command -v pacman >/dev/null 2>&1; then
    missing_greeter_pkgs=()
    pacman -Qq greetd >/dev/null 2>&1 || missing_greeter_pkgs+=(greetd)
    pacman -Qq greetd-tuigreet >/dev/null 2>&1 || missing_greeter_pkgs+=(greetd-tuigreet)
    if [ ${#missing_greeter_pkgs[@]} -gt 0 ]; then
        sudo pacman -S --needed --noconfirm "${missing_greeter_pkgs[@]}"
    fi
fi

echo ":: Configurando Soberano Greeter (greetd + motor 60 FPS WGSL, kb_layout=${KB_LAYOUT})..."
sudo mkdir -p /etc/greetd /var/cache/tuigreet "$GREETER_CACHE/wayle" "$GREETER_CACHE/soberano-lock" /usr/local/bin /usr/local/libexec
sudo install -m 0755 -o root -g root "$LOCK_BIN" /usr/local/bin/soberano-greeter

# Instala/sincroniza a sessão dedicada 0% desktop (Soberano Big Picture) em /usr/share/wayland-sessions/
if [ -f "$DOTFILES_DIR/scripts/soberano-bigpicture-session" ] \
    && [ -f "$DOTFILES_DIR/config/wayland-sessions/soberano-bigpicture.desktop" ]; then
    install_bigpicture_session_files
fi

# Sanity-check installed system binary before changing any DM unit
if ! WAYLAND_DISPLAY="" DISPLAY="" timeout 3 /usr/local/bin/soberano-greeter --check >/dev/null 2>&1; then
    echo "Erro: /usr/local/bin/soberano-greeter --check falhou; mantendo display manager atual intacto." >&2
    exit 1
fi

if id greeter >/dev/null 2>&1; then
    sudo chown greeter:greeter /var/cache/tuigreet 2>/dev/null || true
    sudo chown -R "${USER}:greeter" "$GREETER_CACHE"
    sudo chmod 0775 "$GREETER_CACHE" "$GREETER_CACHE/wayle" "$GREETER_CACHE/soberano-lock"
    getent group video >/dev/null 2>&1 && sudo usermod -aG video greeter 2>/dev/null || true
    getent group render >/dev/null 2>&1 && sudo usermod -aG render greeter 2>/dev/null || true
fi

sync_cache
sudo chmod -R a+rX "$GREETER_CACHE" 2>/dev/null || true

_tmp_hypr="$(sudo mktemp /etc/greetd/.soberano-greeter-hyprland.lua.XXXXXX)"
if sudo tee "$_tmp_hypr" >/dev/null << GREETER_HYPR_EOF
-- Sessão compositor isolada do Soberano Greeter (greetd / Hyprland Lua)
hl.monitor({
    output   = "",
    mode     = "preferred",
    position = "auto",
    scale    = "auto",
})

hl.config({
    input = {
        kb_layout = "${KB_LAYOUT}",
        numlock_by_default = true,
    },
    misc = {
        disable_hyprland_logo = true,
        disable_splash_rendering = true,
        disable_watchdog_warning = true,
        disable_xdg_env_checks = true,
        force_default_wallpaper = 0,
        background_color = 0x000000,
    },
    cursor = {
        no_hardware_cursors = 1,
    },
    animations = {
        enabled = false,
    },
    ecosystem = {
        no_update_news = true,
        no_donation_nag = true,
    },
})

hl.on("hyprland.start", function()
    hl.exec_cmd([[sh -c '/usr/local/bin/soberano-greeter --cmd "\${SOBERANO_TARGET_CMD:-${HYPR_LAUNCH_BIN}}"; rc=\$?; [ "\$rc" -eq 0 ] && touch "\${XDG_RUNTIME_DIR:-/tmp}/soberano-greeter.ok"; hyprctl dispatch "hl.dsp.exit()" >/dev/null 2>&1 || hyprctl dispatch exit >/dev/null 2>&1 || true']])
end)
GREETER_HYPR_EOF
then
    sudo chmod 0644 "$_tmp_hypr"
    if command -v Hyprland >/dev/null 2>&1 && Hyprland --help 2>&1 | grep -q -- '--verify-config'; then
        _verify_xrd="${XDG_RUNTIME_DIR:-}"
        _verify_tmp=""
        if [ -z "$_verify_xrd" ] || [ ! -d "$_verify_xrd" ]; then
            _verify_tmp="$(mktemp -d /tmp/.soberano-hypr-verify.XXXXXX)"
            chmod 700 "$_verify_tmp"
            _verify_xrd="$_verify_tmp"
        fi
        if ! XDG_RUNTIME_DIR="$_verify_xrd" Hyprland --verify-config -c "$_tmp_hypr" >/dev/null 2>&1; then
            echo "Erro: validação Hyprland --verify-config falhou em $_tmp_hypr; abortando." >&2
            [ -n "$_verify_tmp" ] && rm -rf "$_verify_tmp"
            sudo rm -f "$_tmp_hypr"
            exit 1
        fi
        [ -n "$_verify_tmp" ] && rm -rf "$_verify_tmp"
    fi
    sudo mv -f "$_tmp_hypr" /etc/greetd/soberano-greeter-hyprland.lua
    sudo rm -f /etc/greetd/soberano-greeter-hyprland.conf
else
    sudo rm -f "$_tmp_hypr"
    exit 1
fi

_tmp_run="$(sudo mktemp /usr/local/libexec/.soberano-greeter-run.XXXXXX)"
if sudo tee "$_tmp_run" >/dev/null << 'GREETER_RUN_EOF'
#!/usr/bin/env bash
TARGET_CMD="${1:-start-hyprland}"
export SOBERANO_TARGET_CMD="$TARGET_CMD"
export XDG_SESSION_TYPE="wayland"
export XDG_CURRENT_DESKTOP="Hyprland"
export WLR_NO_HARDWARE_CURSORS=1
export WLR_RENDERER_ALLOW_SOFTWARE=1
export XDG_CACHE_HOME="/var/cache/soberano-greeter"
export XDG_CONFIG_HOME="/var/cache/soberano-greeter"
export XDG_DATA_HOME="/var/cache/soberano-greeter"
if [ -e /dev/nvidia0 ]; then
    export LIBVA_DRIVER_NAME="nvidia"
    export __GLX_VENDOR_LIBRARY_NAME="nvidia"
    export NVD_BACKEND="direct"
fi

OK_FLAG="${XDG_RUNTIME_DIR:-/tmp}/soberano-greeter.ok"
rm -f "$OK_FLAG"

if command -v Hyprland >/dev/null 2>&1 && [ -x /usr/local/bin/soberano-greeter ]; then
    Hyprland -c /etc/greetd/soberano-greeter-hyprland.lua >/dev/null 2>&1 || true
    if [ -f "$OK_FLAG" ]; then
        rm -f "$OK_FLAG"
        exit 0
    fi
fi

# Guaranteed automatic fallback if compositor or GPU fails to initialize
if command -v tuigreet >/dev/null 2>&1; then
    exec tuigreet --time --remember --remember-user-session --asterisks --sessions /usr/share/wayland-sessions --cmd "$TARGET_CMD"
fi
exec agreety --cmd "$TARGET_CMD"
GREETER_RUN_EOF
then
    sudo chmod 0755 "$_tmp_run"
    sudo mv -f "$_tmp_run" /usr/local/libexec/soberano-greeter-run
else
    sudo rm -f "$_tmp_run"
    exit 1
fi

GREETD_BACKUP_FILE=""
if [ -f /etc/greetd/config.toml ] && ! grep -q 'soberano-greeter-run' /etc/greetd/config.toml 2>/dev/null; then
    GREETD_BACKUP_FILE="/etc/greetd/config.toml.bak.$(date +%s)"
    sudo cp /etc/greetd/config.toml "$GREETD_BACKUP_FILE"
fi

_tmp_cfg="$(sudo mktemp /etc/greetd/.config.toml.XXXXXX)"
if sudo tee "$_tmp_cfg" >/dev/null << GREETD_EOF
[terminal]
vt = 1

[default_session]
command = "/usr/local/libexec/soberano-greeter-run ${HYPR_LAUNCH_BIN}"
user = "greeter"
GREETD_EOF
then
    sudo chmod 0644 "$_tmp_cfg"
    sudo mv -f "$_tmp_cfg" /etc/greetd/config.toml
else
    sudo rm -f "$_tmp_cfg"
    exit 1
fi

# Atomic DM handoff: disable competing DM ONLY now, and roll back immediately if enabling greetd fails
if [ -n "$COMPETING_DM" ] && [ "$REPLACE_DM" = true ]; then
    echo ":: Desabilitando display manager anterior (${COMPETING_DM}.service) e habilitando greetd.service..."
    sudo systemctl disable "${COMPETING_DM}.service" >/dev/null 2>&1 || true
fi

rollback_dm() {
    if [ -n "$GREETD_BACKUP_FILE" ] && [ -f "$GREETD_BACKUP_FILE" ]; then
        sudo cp -f "$GREETD_BACKUP_FILE" /etc/greetd/config.toml 2>/dev/null || true
    fi
    if [ -n "$COMPETING_DM" ] && [ "$REPLACE_DM" = true ]; then
        echo ":: Executando rollback automático para ${COMPETING_DM}.service..." >&2
        sudo systemctl disable greetd.service >/dev/null 2>&1 || true
        sudo systemctl enable "${COMPETING_DM}.service" >/dev/null 2>&1 || true
    fi
}

if ! sudo systemctl enable greetd.service >/dev/null 2>&1; then
    echo "Erro: falha ao habilitar greetd.service!" >&2
    rollback_dm
    exit 1
fi

if ! greeter_is_active; then
    echo "Erro: verificação final do Soberano Greeter falhou!" >&2
    rollback_dm
    exit 1
fi

echo "✓ Soberano Greeter (WGSL 60 FPS + seletor visual unificado Tab/clique nos 23 temas + fallback tuigreet) ativado e validado para o próximo boot!"
echo "  Tema, paleta Matugen, wallpaper e config do Bloqueio sincronizados em $GREETER_CACHE."
if [ -f /usr/share/wayland-sessions/soberano-bigpicture.desktop ]; then
    echo "  Sessão Console Dedicada (0% Desktop) instalada — use Tab ou clique em BIG PICTURE no Greeter."
fi

# Instalação validada: registra a revisão do instalador (para o updater saber
# quando reaplicar sem comparar arquivo por arquivo) e limpa qualquer opt-out antigo.
mkdir -p "$STATE_DIR" 2>/dev/null || true
rm -f "$GREETER_OPTOUT_MARKER" 2>/dev/null || true
if [ -w "$GREETER_CACHE" ] && command -v sha256sum >/dev/null 2>&1; then
    _setup_hash="$(sha256sum "$SCRIPT_PATH" 2>/dev/null | awk '{print $1}' || true)"
    [ -n "$_setup_hash" ] && printf '%s\n' "$_setup_hash" > "$GREETER_SETUP_HASH_FILE" 2>/dev/null || true
fi

# Optional removal of old DM package ONLY after greetd + soberano-greeter are verified active
if [ "$REMOVE_OLD_DM" = true ] && [ -n "$COMPETING_DM" ]; then
    old_pkg="$(dm_package_name "$COMPETING_DM")"
    if [ -n "$old_pkg" ]; then
        if pkg_is_unneeded "$old_pkg"; then
            echo ":: Removendo gerenciador de login antigo (${old_pkg})..."
            sudo pacman -R --noconfirm "$old_pkg" \
                && echo "✓ Pacote antigo '${old_pkg}' removido com segurança." \
                || echo "! Não foi possível remover '${old_pkg}' (mantido apenas desabilitado)."
        else
            echo "! '${old_pkg}' foi desabilitado mas mantido instalado porque outro metapacote depende dele."
        fi
    fi
fi

offer_legacy_lock_cleanup
