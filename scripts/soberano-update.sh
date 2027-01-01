#!/usr/bin/env bash
# ==============================================================================
# Soberano — Auto-Updater & Zero-Breakage Upgrade Engine
# Synchronizes local dotfiles with remote repository, preserves machine/runtime
# state, syncs symlinks & systemd units, rebuilds changed Rust tools, and
# reloads active desktop services selectively.
# ==============================================================================
set -euo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_PATH")" && pwd)"
DOTFILES_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/soberano"

BACKGROUND=false
RESUME=false
RESUME_FROM=""
RESUME_CONFLICT=false
REPAIR_LOCAL=false
for arg in "$@"; do
    case "$arg" in
        --background|--auto|--silent|--quiet|-q)
            BACKGROUND=true
            ;;
        --resume)
            RESUME=true
            ;;
        --resume=*)
            RESUME=true
            RESUME_FROM="${arg#--resume=}"
            ;;
        --stash-conflict)
            RESUME_CONFLICT=true
            ;;
        --repair-local)
            REPAIR_LOCAL=true
            ;;
        --doctor|--repair|--report)
            if [ -x "$DOTFILES_DIR/scripts/soberano-doctor.sh" ]; then
                exec bash "$DOTFILES_DIR/scripts/soberano-doctor.sh" "$@"
            fi
            ;;
    esac
done

mkdir -p "$STATE_DIR" 2>/dev/null || true
UPDATE_LOG="$STATE_DIR/last-update.log"
PENDING_MARKER="$STATE_DIR/update-pending-from"
# Durable backup across interruptions/reboots; removed only after post_pull completes.
BACKUP_DIR="$STATE_DIR/update-runtime-backup"

# Same light-mode detection as soberano-theme-style: cache marker is authoritative,
# falling back to the perceived luminance of the active GTK palette when missing.
theme_is_light_active() {
    local light_file="${XDG_CACHE_HOME:-$HOME/.cache}/soberano_matugen_light.txt"
    if [ -f "$light_file" ]; then
        local marker
        marker="$(tr -d '[:space:]' < "$light_file" 2>/dev/null || true)"
        case "$marker" in
            true|TRUE|True) return 0 ;;
            false|FALSE|False) return 1 ;;
        esac
    fi
    local colors="$CONFIG_DIR/gtk-4.0/colors.css" line hex r g b lum
    [ -r "$colors" ] || return 1
    while IFS= read -r line; do
        case "$line" in
            *"@define-color window_bg_color "*)
                hex="${line#*@define-color window_bg_color }"
                hex="${hex%%;*}"
                hex="$(printf '%s' "$hex" | tr -d '[:space:]')"
                [ "${#hex}" -eq 7 ] || return 1
                case "$hex" in '#'*) ;; *) return 1 ;; esac
                hex="${hex#\#}"
                case "$hex" in *[!0-9A-Fa-f]*) return 1 ;; esac
                r=$((16#${hex:0:2})); g=$((16#${hex:2:2})); b=$((16#${hex:4:2}))
                lum=$((299 * r + 587 * g + 114 * b))
                [ "$lum" -gt 114750 ]
                return $?
                ;;
        esac
    done < "$colors"
    return 1
}

log_event() {
    printf '[%s] %s\n' "$(date -Is)" "$1" >> "$UPDATE_LOG" 2>/dev/null || true
}

if [ "$RESUME" = false ] && [ "$REPAIR_LOCAL" = false ]; then
    : > "$UPDATE_LOG" 2>/dev/null || true
    log_event "start args=($*)"
fi

on_update_err() {
    local rc="$?" line="${1:-?}" cmd="${2:-?}"
    log_event "ERROR rc=${rc} line=${line} cmd=${cmd}"
    if [ "$IS_TTY" = true ]; then
        printf ':: [Erro] soberano-update falhou na linha %s (rc=%s). Log: %s\n' "$line" "$rc" "$UPDATE_LOG" >&2
        printf ':: Dica: rode "soberano-doctor --fix --report" para tentar auto-cura e gerar diagnóstico.\n' >&2
    elif command -v notify-send >/dev/null 2>&1; then
        notify-send -u critical -a "Soberano" "Falha no Update (linha ${line})" \
            "Rode 'soberano-doctor --fix --report' para auto-cura e diagnóstico." 2>/dev/null || true
    fi
}
trap 'on_update_err "$LINENO" "$BASH_COMMAND"' ERR

IS_TTY=false
if [ -t 1 ]; then
    IS_TTY=true
fi

notify() {
    local title="$1"
    local msg="$2"
    local urgency="${3:-normal}"
    if [ "$IS_TTY" = true ]; then
        printf ":: [%s] %s\n" "$title" "$msg"
    fi
    # In background timer mode, suppress noisy "checking / up to date" popups
    if [ "$BACKGROUND" = true ] && [ "$urgency" = "low" ]; then
        return 0
    fi
    if command -v notify-send >/dev/null 2>&1; then
        notify-send -u "$urgency" -a "Soberano" "$title" "$msg" 2>/dev/null || true
    fi
}

# Notifica atualizações de pacotes Arch/AUR pendentes em execuções automáticas
# (sem nunca rodar sudo/pacman em segundo plano). Controlado por AUTO_UPDATE_NOTIFY_SYS em system.conf.
check_system_updates_notice() {
    [ "$BACKGROUND" = true ] || return 0
    # When the root autonomous system updater timer is active, it handles OS updates and notices itself.
    if command -v systemctl >/dev/null 2>&1 && systemctl is-active --quiet soberano-sysup-auto.timer 2>/dev/null; then
        return 0
    fi
    local notify_sys="true"
    if [ -f "$CONFIG_DIR/soberano/system.conf" ]; then
        local ns_line
        ns_line="$(grep -m1 '^AUTO_UPDATE_NOTIFY_SYS=' "$CONFIG_DIR/soberano/system.conf" 2>/dev/null | cut -d= -f2 | tr -d '"' | tr -d ' ' || true)"
        [ -n "$ns_line" ] && notify_sys="$ns_line"
    fi
    [ "$notify_sys" = "true" ] || return 0

    local repo_n=0 aur_n=0
    if command -v checkupdates >/dev/null 2>&1; then
        repo_n="$(checkupdates 2>/dev/null | grep -c '[^[:space:]]' || true)"
    fi
    if command -v yay >/dev/null 2>&1; then
        aur_n="$(yay -Qua 2>/dev/null | grep -c '[^[:space:]]' || true)"
    elif command -v paru >/dev/null 2>&1; then
        aur_n="$(paru -Qua 2>/dev/null | grep -c '[^[:space:]]' || true)"
    fi

    local total=$((repo_n + aur_n))
    local marker="${XDG_CACHE_HOME:-$HOME/.cache}/soberano-sysup-notified.txt"
    if [ "$total" -le 0 ]; then
        rm -f "$marker" 2>/dev/null || true
        return 0
    fi
    local prev=""
    [ -f "$marker" ] && prev="$(cat "$marker" 2>/dev/null || true)"
    local cur="${repo_n}:${aur_n}"
    if [ "$prev" != "$cur" ]; then
        printf '%s\n' "$cur" > "$marker" 2>/dev/null || true
        if command -v notify-send >/dev/null 2>&1 && [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]; then
            notify-send -u normal -a "Soberano" "Atualizações do Sistema (${total})" \
                "${repo_n} oficial(is) e ${aur_n} AUR aguardando. Clique no botão de upgrade da barra ou pressione Super + Alt + U." 2>/dev/null || true
        fi
    fi
}

# Quickshell aposentado: oferece a remoção uma vez. Com TTY pergunta no
# terminal; vindo do botão da barra (sem TTY) abre uma janela para a pergunta;
# Aposentadoria segura dos 12 pacotes legados substituídos pela suíte Rust.
# - Em modo interativo (terminal): pergunta uma única vez ([s/N]) listando os elegíveis.
# - Em modo --background / não interativo: não chama sudo; se o modo autônomo não estiver
#   ativo (ele mesmo limpa logo em seguida), envia uma notificação única por conjunto detectado.
offer_legacy_retirement() {
    [ "${SOBERANO_SKIP_LEGACY_PROMPT:-0}" = "1" ] && return 0
    command -v pacman >/dev/null 2>&1 || return 0
    local script="$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh"
    if [ ! -x "$script" ]; then
        offer_quickshell_retirement
        return 0
    fi

    local legacy_list
    legacy_list="$(bash "$script" --list 2>/dev/null || true)"
    local stamp="$STATE_DIR/legacy-cleanup-noticed"
    if [ -z "$legacy_list" ]; then
        rm -f "$stamp" 2>/dev/null || true
        return 0
    fi

    if [ "$BACKGROUND" != true ] && { [ "$IS_TTY" = true ] || [ "${SOBERANO_CLEANUP_FORCE_TTY:-0}" = "1" ]; }; then
        bash "$script" --only all || true
        return 0
    fi

    # Quando o Modo Autônomo está ativo, o helper root remove os legados no passo seguinte.
    if [ -x /usr/local/libexec/soberano-sysup-helper ] && [ -f /etc/soberano/sysup-auto.conf ]; then
        return 0
    fi

    local sig prev_sig=""
    sig="$(printf '%s\n' "$legacy_list" | sort | paste -sd, -)"
    [ -f "$stamp" ] && prev_sig="$(cat "$stamp" 2>/dev/null || true)"
    if [ "$sig" != "$prev_sig" ]; then
        mkdir -p "$STATE_DIR" 2>/dev/null || true
        printf '%s\n' "$sig" > "$stamp" 2>/dev/null || true
        notify "Pacotes Legados Removíveis" \
            "Substituídos pela suíte Rust Soberano: ${sig}. Abra Super + Alt + U (Remover Legados) ou rode soberano-cleanup-legacy." \
            "low"
    fi
}

# no timer (--background) fica só o aviso do launcher.
offer_quickshell_retirement() {
    local marker="${XDG_CACHE_HOME:-$HOME/.cache}/soberano-quickshell-offered"
    [ -e "$marker" ] && return 0
    [ -d "$DOTFILES_DIR/config/quickshell" ] && return 0
    [ -x "$DOTFILES_DIR/scripts/soberano-cleanup-quickshell.sh" ] || return 0
    command -v pacman >/dev/null 2>&1 || return 0
    pacman -Qq quickshell >/dev/null 2>&1 || return 0

    if [ "$IS_TTY" = true ]; then
        bash "$DOTFILES_DIR/scripts/soberano-cleanup-quickshell.sh" || true
    elif [ "$BACKGROUND" != true ] && [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] \
        && command -v kitty >/dev/null 2>&1; then
        setsid kitty --title "Soberano — Quickshell" sh -c '
            "$1"
            printf "\nPressione Enter para fechar.\n"
            read -r _
        ' sh "$DOTFILES_DIR/scripts/soberano-cleanup-quickshell.sh" >/dev/null 2>&1 &
    fi
}

# ------------------------------------------------------------------------------
# Migrações versionadas: migrations/NNNN-*.sh rodam uma vez por máquina, mesmo
# quando não há commit novo (BEHIND=0). O executor fica no repo, então a lógica
# nova já vale na primeira execução em que este updater roda — inclusive vinda
# de builds antigas, que só precisam de um ciclo do timer/click para pegar.
# ------------------------------------------------------------------------------
run_migrations() {
    local migrate="$DOTFILES_DIR/scripts/soberano-migrate.sh"
    [ -x "$migrate" ] || return 0
    local out rc=0
    out=$(DOTFILES_DIR="$DOTFILES_DIR" CONFIG_DIR="$CONFIG_DIR" \
        bash "$migrate" 2>&1) || rc=$?
    if [ "$IS_TTY" = true ] && [ -n "$out" ]; then
        printf '%s\n' "$out"
    fi
    if [ "$rc" -ne 0 ]; then
        notify "Migração pendente" "Uma migração falhou; o restante da atualização foi mantido. O sistema tenta de novo na próxima execução. Log: ${STATE_DIR}/logs" "critical"
    fi
    return 0
}

# Guarda cópia + patch de tudo que o cliente editou em arquivo rastreado (e dos
# untracked, como user_binds.lua) antes de qualquer stash/reset. É o seguro
# contra o reset --hard do conflito.
EDIT_BACKUP_DIR=""
prune_edit_backups() {
    local old
    ls -1dt "$STATE_DIR"/backups/*/ 2>/dev/null | tail -n +11 | while IFS= read -r old; do
        rm -rf "$old"
    done || true
}

backup_tracked_edits() {
    local files=() rel ts dir
    mapfile -t files < <(
        git diff --name-only HEAD 2>/dev/null || true
        git ls-files --others --exclude-standard 2>/dev/null || true
    )
    # Os overrides do cliente são ignorados pelo git; entram sempre na cópia.
    for rel in "$DOTFILES_DIR"/config/hypr/config/user_*.lua; do
        [ -f "$rel" ] || continue
        files+=("${rel#"$DOTFILES_DIR/"}")
    done
    [ ${#files[@]} -gt 0 ] || return 0

    ts="$(date +%Y%m%d-%H%M%S)"
    dir="$STATE_DIR/backups/$ts"
    mkdir -p "$dir/files" 2>/dev/null || return 0

    for rel in "${files[@]}"; do
        case " ${RUNTIME_FILES[*]-} ${LOCAL_BINARIES[*]-} " in
            *" $rel "*) continue ;;
        esac
        [ -f "$DOTFILES_DIR/$rel" ] || continue
        mkdir -p "$dir/files/$(dirname "$rel")"
        cp -a "$DOTFILES_DIR/$rel" "$dir/files/$rel" 2>/dev/null || true
    done
    git diff --binary HEAD > "$dir/tracked.patch" 2>/dev/null || true
    printf '%s\n' "${files[@]}" > "$dir/ARQUIVOS.txt"
    EDIT_BACKUP_DIR="$dir"
    mkdir -p "$STATE_DIR"
    printf '%s\n' "$dir" > "$STATE_DIR/last-edit-backup"
    prune_edit_backups
}

# Registra HEAD em ~/.local/state/soberano/last-good-rev sempre que o Hyprland
# estiver saudável (sem configerrors) ou quando fora de sessão gráfica.
record_last_good_rev() {
    local head_rev
    head_rev="$(git -C "$DOTFILES_DIR" rev-parse HEAD 2>/dev/null || true)"
    [ -n "$head_rev" ] || return 0
    if command -v hyprctl >/dev/null 2>&1 && [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
        local errors
        errors="$(hyprctl configerrors 2>/dev/null || true)"
        case "$errors" in
            ""|"no errors"*) ;;
            *) return 1 ;;
        esac
    fi
    mkdir -p "$STATE_DIR" 2>/dev/null || true
    printf '%s\n' "$head_rev" > "$STATE_DIR/last-good-rev" 2>/dev/null || true
    return 0
}

# Gate pós-reload: se o Hyprland recusar a config nova, avisa com o commit
# anterior e o backup à mão em vez de deixar o desktop silenciosamente torto.
check_hypr_config() {
    local old_rev="${1:-}"
    command -v hyprctl >/dev/null 2>&1 || return 0
    [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] || return 0

    local errors
    errors="$(hyprctl configerrors 2>/dev/null || true)"
    case "$errors" in
        ""|"no errors"*)
            record_last_good_rev || true
            return 0
            ;;
    esac

    local detail backup_note=""
    detail="$(printf '%s' "$errors" | head -3 | tr '\n' ' ')"
    [ -n "${EDIT_BACKUP_DIR:-}" ] && backup_note=" Edições: ${EDIT_BACKUP_DIR}."
    notify "Hyprland recusou a configuração" \
        "Erro depois do commit ${old_rev:-anterior}. Para voltar: git reset --hard ${old_rev:-HEAD^} && hyprctl reload.${backup_note} ${detail}" \
        "critical"
}

# Recarrega o live wallpaper ativo com os binários recém-instalados. Sem isso,
# engine e watcher continuam rodando o inode antigo até o próximo wallpaper.
reload_active_livewallpaper_after_update() {
    local picker="$DOTFILES_DIR/scripts/wallpaper-picker-rs"
    local state_file="${XDG_CACHE_HOME:-$HOME/.cache}/soberano_livewallpaper.state"
    [ -x "$picker" ] || return 0
    [ -s "$state_file" ] || return 0

    local live_active=false
    if command -v systemctl >/dev/null 2>&1 \
        && systemctl --user is-active --quiet soberano-livewallpaper.service 2>/dev/null; then
        live_active=true
    elif command -v pgrep >/dev/null 2>&1 \
        && { pgrep -f '(^|/)linux-wallpaperengine([[:space:]]|$)' >/dev/null 2>&1 \
            || pgrep -f '(^|/)mpvpaper([[:space:]]|$)' >/dev/null 2>&1; }; then
        live_active=true
    fi
    [ "$live_active" = true ] || return 0

    if command -v timeout >/dev/null 2>&1; then
        timeout 15 "$picker" --live-reload >/dev/null 2>&1 || true
    else
        "$picker" --live-reload >/dev/null 2>&1 || true
    fi
}

# Updaters anteriores ao backup de runtime podiam deixar o índice não
# resolvido (`git stash pop` falhou e ninguém olhou). Sem isso, todo pull
# seguinte falha e a máquina fica presa numa versão antiga para sempre.
recover_unmerged_tree() {
    git ls-files -u 2>/dev/null | grep -q . || return 0

    local ts dir rel
    ts="$(date +%Y%m%d-%H%M%S)"
    dir="$STATE_DIR/backups/${ts}-conflito"
    mkdir -p "$dir/files" 2>/dev/null || return 0

    while IFS= read -r rel; do
        [ -n "$rel" ] || continue
        [ -f "$DOTFILES_DIR/$rel" ] || continue
        mkdir -p "$dir/files/$(dirname "$rel")"
        cp -a "$DOTFILES_DIR/$rel" "$dir/files/$rel" 2>/dev/null || true
    done < <(
        git diff --name-only HEAD 2>/dev/null || true
        git diff --name-only --diff-filter=U 2>/dev/null || true
    )
    git diff HEAD --binary > "$dir/working-tree.patch" 2>/dev/null || true
    git stash show -p --binary "stash@{0}" > "$dir/stash-0.patch" 2>/dev/null || true
    git stash list > "$dir/stashes.txt" 2>/dev/null || true
    printf 'recuperado em %s, HEAD %s\n' "$(date -Is)" "$(git rev-parse --short HEAD 2>/dev/null || echo '?')" \
        > "$dir/LEIA-ME.txt"

    git reset --hard HEAD --quiet 2>/dev/null || true
    EDIT_BACKUP_DIR="$dir"
    mkdir -p "$STATE_DIR" 2>/dev/null || true
    printf '%s\n' "$dir" > "$STATE_DIR/last-edit-backup"
    prune_edit_backups
    notify "Conflitos antigos recuperados" \
        "Restos de uma atualização anterior foram limpos. Suas edições estão em ${dir} e no git stash. O desktop volta a receber atualizações." \
        "normal"
}

# O updater mudou no pull? Re-executa o arquivo recém-chegado e deixa a lógica
# nova terminar o serviço na mesma execução, sem esperar o próximo ciclo.
reexec_if_updater_changed() {
    local old_head="$1" new_head="$2"
    [ "$RESUME" = true ] && return 0
    git diff --quiet "$old_head" "$new_head" -- scripts/soberano-update.sh 2>/dev/null && return 0

    local args=("--resume=$old_head")
    [ "$BACKGROUND" = true ] && args+=("--background")
    [ "${STASH_CONFLICT:-false}" = true ] && args+=("--stash-conflict")
    [ "$IS_TTY" = true ] && printf ':: Novo atualizador recebido; retomando com a lógica nova...\n'
    # Mantém o backup durável até o post_pull concluir; o --resume restaura e limpa.
    exec bash "$SCRIPT_PATH" "${args[@]}"
}

# Garante que apps GTK3/GTK4 (ex.: Nemo) sigam o modo escuro + paleta Matugen
# e que "Abrir pasta" use o gerenciador de arquivos (e não o terminal Kitty).
ensure_gtk_and_mime_defaults() {
    mkdir -p "$CONFIG_DIR/gtk-3.0" "$CONFIG_DIR/gtk-4.0" 2>/dev/null || true

    local is_light="false"
    if theme_is_light_active; then
        is_light="true"
    fi

    local gtk_theme="Adwaita-dark"
    local prefer_dark="1"
    local color_scheme="prefer-dark"
    if [ "$is_light" = "true" ]; then
        prefer_dark="0"
        color_scheme="prefer-light"
        if [ -d "/usr/share/themes/adw-gtk3" ] || [ -d "$HOME/.local/share/themes/adw-gtk3" ]; then
            gtk_theme="adw-gtk3"
        else
            gtk_theme="Adwaita"
        fi
    elif [ -d "/usr/share/themes/adw-gtk3-dark" ] || [ -d "$HOME/.local/share/themes/adw-gtk3-dark" ]; then
        gtk_theme="adw-gtk3-dark"
    fi

    for gver in gtk-3.0 gtk-4.0; do
        local gcss="$CONFIG_DIR/$gver/gtk.css"
        if [ ! -f "$gcss" ]; then
            printf '@import url("colors.css");\n' > "$gcss"
        elif ! grep -q 'colors\.css' "$gcss" 2>/dev/null; then
            local tmp_css
            tmp_css="$(mktemp)"
            printf '@import url("colors.css");\n' > "$tmp_css"
            cat "$gcss" >> "$tmp_css"
            mv -f "$tmp_css" "$gcss"
        fi
        if [ -f "$CONFIG_DIR/$gver/soberano-theme.css" ] && ! grep -q 'soberano-theme\.css' "$gcss" 2>/dev/null; then
            printf '@import url("soberano-theme.css");\n' >> "$gcss"
        fi

        local gini="$CONFIG_DIR/$gver/settings.ini"
        if [ ! -f "$gini" ]; then
            printf '[Settings]\ngtk-application-prefer-dark-theme=%s\ngtk-theme-name=%s\n' "$prefer_dark" "$gtk_theme" > "$gini"
        else
            grep -q '^\[Settings\]' "$gini" || sed -i '1i [Settings]' "$gini"
            if grep -q '^gtk-application-prefer-dark-theme=' "$gini"; then
                sed -i "s/^gtk-application-prefer-dark-theme=.*/gtk-application-prefer-dark-theme=${prefer_dark}/" "$gini"
            else
                printf 'gtk-application-prefer-dark-theme=%s\n' "$prefer_dark" >> "$gini"
            fi
            if grep -q '^gtk-theme-name=' "$gini"; then
                # Atualiza os temas gerenciados pelo Soberano (claro/escuro) sem
                # sobrescrever um tema customizado escolhido pelo cliente.
                _cur_gt_name="$(sed -n 's/^gtk-theme-name=//p' "$gini" | head -n1)"
                case "$_cur_gt_name" in
                    ""|Adwaita|Adwaita-dark|adw-gtk3|adw-gtk3-dark)
                        sed -i "s/^gtk-theme-name=.*/gtk-theme-name=${gtk_theme}/" "$gini"
                        ;;
                esac
            else
                printf 'gtk-theme-name=%s\n' "$gtk_theme" >> "$gini"
            fi
        fi
    done

    if command -v gsettings >/dev/null 2>&1; then
        gsettings set org.gnome.desktop.interface color-scheme "$color_scheme" >/dev/null 2>&1 || true
        local cur_gt
        cur_gt="$(gsettings get org.gnome.desktop.interface gtk-theme 2>/dev/null | tr -d "'" || true)"
        if [ -z "$cur_gt" ] || [ "$cur_gt" = "Adwaita" ] || [ "$cur_gt" = "Adwaita-dark" ] \
            || [ "$cur_gt" = "adw-gtk3" ] || [ "$cur_gt" = "adw-gtk3-dark" ]; then
            gsettings set org.gnome.desktop.interface gtk-theme "$gtk_theme" >/dev/null 2>&1 || true
        fi
    fi

    if command -v xdg-mime >/dev/null 2>&1; then
        local cur_mime
        cur_mime="$(xdg-mime query default inode/directory 2>/dev/null || true)"
        if [ -f "$HOME/.local/share/applications/soberano-files.desktop" ]; then
            if [ -z "$cur_mime" ] || [ "$cur_mime" = "kitty-open.desktop" ] || [ "$cur_mime" = "nemo.desktop" ]; then
                xdg-mime default soberano-files.desktop inode/directory >/dev/null 2>&1 || true
            fi
        elif [ -f /usr/share/applications/nemo.desktop ]; then
            if [ -z "$cur_mime" ] || [ "$cur_mime" = "kitty-open.desktop" ]; then
                xdg-mime default nemo.desktop inode/directory >/dev/null 2>&1 || true
            fi
        fi
    fi
}

# Avisa uma única vez por revisão se o helper privilegiado de energia ainda não foi
# instalado (comum em máquinas atualizadas via soberano-update a partir de v2.0.x) ou se
# a cópia root ficou desatualizada em relação a scripts/soberano-power-rs. O sudoers não
# valida hash, então um helper antigo continuaria sendo executado sem qualquer aviso.
check_power_helper_notice() {
    local src="$DOTFILES_DIR/scripts/soberano-power-rs"
    [ -x "$src" ] || return 0
    local helper="/usr/local/libexec/soberano-power-helper"
    mkdir -p "$STATE_DIR" 2>/dev/null || true
    local cur_rev
    cur_rev="$(git -C "$DOTFILES_DIR" rev-parse --short HEAD 2>/dev/null || echo 'v2')"
    if [ -x "$helper" ] && timeout 2 sudo -n -l "$helper" --apply-hw balanced >/dev/null 2>&1; then
        if cmp -s "$helper" "$src" 2>/dev/null; then
            rm -f "$STATE_DIR/power-helper-notice-rev" "$STATE_DIR/power-helper-stale-rev" 2>/dev/null || true
            return 0
        fi
        local stale_marker="$STATE_DIR/power-helper-stale-rev"
        if [ -f "$stale_marker" ] && [ "$(cat "$stale_marker" 2>/dev/null)" = "$cur_rev" ]; then
            return 0
        fi
        printf '%s\n' "$cur_rev" > "$stale_marker"
        if [ "$IS_TTY" = true ]; then
            printf ':: Dica GameMode/Energia: o helper root está numa versão anterior. Para atualizar (1 senha): soberano-power --install-helper\n'
        else
            notify "GameMode / Energia: helper desatualizado" \
                "Sua cópia root do helper está numa versão anterior à de scripts/soberano-power-rs. Para atualizar: rode 1x no terminal: soberano-power --install-helper" \
                "normal"
        fi
        return 0
    fi
    local marker="$STATE_DIR/power-helper-notice-rev"
    if [ -f "$marker" ] && [ "$(cat "$marker" 2>/dev/null)" = "$cur_rev" ]; then
        return 0
    fi
    printf '%s\n' "$cur_rev" > "$marker"
    if [ "$IS_TTY" = true ]; then
        printf ':: Dica GameMode/Energia: rode 1x "soberano-power --install-helper" para ativar o tuning root sem pedir senha novamente.\n'
    else
        notify "GameMode / Energia (1 passo pendente)" \
            "Rode uma única vez no terminal: soberano-power --install-helper (pede senha só 1x para liberar CPU/GPU sem senha no GameMode)." \
            "normal"
    fi
}

# Avisa (1x por revisão) apenas quando o Modo Autônomo JÁ está ativo e a cópia root
# /usr/local/libexec/soberano-sysup-helper ficou numa versão anterior à de scripts/soberano-sysup-rs.
check_sysup_helper_notice() {
    local helper="/usr/local/libexec/soberano-sysup-helper"
    local src="$DOTFILES_DIR/scripts/soberano-sysup-rs"
    [ -x "$helper" ] && [ -f /etc/soberano/sysup-auto.conf ] && [ -x "$src" ] || return 0
    if cmp -s "$helper" "$src" 2>/dev/null; then
        rm -f "$STATE_DIR/sysup-helper-notice-rev" 2>/dev/null || true
        return 0
    fi
    mkdir -p "$STATE_DIR" 2>/dev/null || true
    local marker="$STATE_DIR/sysup-helper-notice-rev"
    local cur_rev
    cur_rev="$(git -C "$DOTFILES_DIR" rev-parse --short HEAD 2>/dev/null || echo 'v2')"
    if [ -f "$marker" ] && [ "$(cat "$marker" 2>/dev/null)" = "$cur_rev" ]; then
        return 0
    fi
    printf '%s\n' "$cur_rev" > "$marker"
    if [ "$IS_TTY" = true ]; then
        printf ':: Dica Modo Autônomo: o helper root está numa versão anterior. Para atualizar (1 senha): sudo "%s" --install-auto-helper --user "%s"\n' "$src" "$USER"
    else
        notify "Modo Autônomo: helper atualizado disponível" \
            "Sua cópia root do Modo Autônomo está numa versão anterior. Para atualizar: abra Super + Alt + U (Revogar/Ativar) ou rode soberano-doctor." \
            "low"
    fi
}

# ------------------------------------------------------------------------------
# Login gráfico: ativa/atualiza o Soberano Greeter e a sessão Big Picture sem
# passo manual. Com sudo -n (ou em terminal interativo, onde o sudo pede a senha
# uma vez) o updater substitui o gerenciador de login atual mantendo o pacote
# antigo instalado como reserva. Opt-out explícito (assistente interativo) fica
# registrado em ~/.local/state/soberano/greeter-optout e é respeitado.
# ------------------------------------------------------------------------------
greeter_system_stale() {
    [ -x /usr/local/bin/soberano-greeter ] || return 0
    [ -x /usr/local/libexec/soberano-greeter-run ] || return 0
    [ -f /etc/greetd/soberano-greeter-hyprland.lua ] || return 0
    cmp -s "$DOTFILES_DIR/scripts/soberano-lock-rs" /usr/local/bin/soberano-greeter 2>/dev/null || return 0
    grep -q 'disable_watchdog_warning' /etc/greetd/soberano-greeter-hyprland.lua 2>/dev/null || return 0
    grep -q 'hl\.dsp\.exit' /etc/greetd/soberano-greeter-hyprland.lua 2>/dev/null || return 0
    if [ -f "$DOTFILES_DIR/scripts/soberano-bigpicture-session" ]; then
        [ -x /usr/local/bin/soberano-bigpicture-session ] || return 0
        cmp -s "$DOTFILES_DIR/scripts/soberano-bigpicture-session" /usr/local/bin/soberano-bigpicture-session 2>/dev/null || return 0
    fi
    if [ -f "$DOTFILES_DIR/config/wayland-sessions/soberano-bigpicture.desktop" ]; then
        [ -f /usr/share/wayland-sessions/soberano-bigpicture.desktop ] || return 0
        cmp -s "$DOTFILES_DIR/config/wayland-sessions/soberano-bigpicture.desktop" /usr/share/wayland-sessions/soberano-bigpicture.desktop 2>/dev/null || return 0
    fi
    if [ -n "${CHANGED_FILES:-}" ] && printf '%s\n' "$CHANGED_FILES" | grep -qE '^scripts/soberano-setup-greeter\.sh$'; then
        return 0
    fi
    local setup_sh="$DOTFILES_DIR/scripts/soberano-setup-greeter.sh"
    if command -v sha256sum >/dev/null 2>&1; then
        local want cur hash_file="/var/cache/soberano-greeter/soberano-greeter-setup.sha256"
        want="$(sha256sum "$setup_sh" 2>/dev/null | awk '{print $1}')"
        if [ -n "$want" ]; then
            [ -f "$hash_file" ] || return 0
            cur="$(tr -d '[:space:]' < "$hash_file" 2>/dev/null || true)"
            [ "$want" != "$cur" ] && return 0
        fi
    fi
    return 1
}

bigpicture_session_stale() {
    if [ -f "$DOTFILES_DIR/scripts/soberano-bigpicture-session" ]; then
        [ -x /usr/local/bin/soberano-bigpicture-session ] || return 0
        cmp -s "$DOTFILES_DIR/scripts/soberano-bigpicture-session" /usr/local/bin/soberano-bigpicture-session 2>/dev/null || return 0
    fi
    if [ -f "$DOTFILES_DIR/config/wayland-sessions/soberano-bigpicture.desktop" ]; then
        [ -f /usr/share/wayland-sessions/soberano-bigpicture.desktop ] || return 0
        cmp -s "$DOTFILES_DIR/config/wayland-sessions/soberano-bigpicture.desktop" /usr/share/wayland-sessions/soberano-bigpicture.desktop 2>/dev/null || return 0
    fi
    return 1
}

update_can_elevate() {
    [ "${SOBERANO_PROJECT_ONLY:-0}" = "1" ] && return 1
    [ "$(id -u)" -eq 0 ] && return 0
    sudo -n true 2>/dev/null && return 0
    [ "$BACKGROUND" != true ] && [ -t 0 ] && [ -t 1 ]
}

ensure_greeter_login() {
    local setup_sh="$DOTFILES_DIR/scripts/soberano-setup-greeter.sh"
    [ -x "$setup_sh" ] || return 0
    bash "$setup_sh" --sync-only 2>/dev/null || true

    local can_root=false
    update_can_elevate && can_root=true
    local marker="$STATE_DIR/greeter-migrate-noticed"
    local cur_rev
    cur_rev="$(git -C "$DOTFILES_DIR" rev-parse --short HEAD 2>/dev/null || echo 'v2')"

    if bash "$setup_sh" --check 2>/dev/null; then
        if greeter_system_stale; then
            if [ "$can_root" = true ]; then
                SOBERANO_SKIP_LEGACY_LOCK_PROMPT=1 bash "$setup_sh" --non-interactive >/dev/null 2>&1 \
                    || log_event "ensure_greeter_login: refresh falhou"
            elif [ ! -f "$marker" ] || [ "$(cat "$marker" 2>/dev/null)" != "$cur_rev" ]; then
                printf '%s\n' "$cur_rev" > "$marker" 2>/dev/null || true
                notify "Soberano Greeter desatualizado" \
                    "A tela de login instalada está defasada em relação à versão atual. Rode 1x: soberano-setup-greeter" \
                    "low"
            fi
        else
            rm -f "$marker" 2>/dev/null || true
        fi
        return 0
    fi

    if [ -f "$STATE_DIR/greeter-optout" ]; then
        # Escolha explícita de manter outro gerenciador: só garante a sessão Big Picture.
        if bigpicture_session_stale && [ "$can_root" = true ]; then
            SOBERANO_SKIP_LEGACY_LOCK_PROMPT=1 bash "$setup_sh" --install-bigpicture-session >/dev/null 2>&1 || true
        fi
        return 0
    fi

    if [ "$can_root" = true ]; then
        if SOBERANO_SKIP_LEGACY_LOCK_PROMPT=1 bash "$setup_sh" --replace-dm --non-interactive; then
            rm -f "$marker" 2>/dev/null || true
            log_event "ensure_greeter_login: Soberano Greeter ativado automaticamente"
        else
            log_event "ensure_greeter_login: falha ao ativar Soberano Greeter"
            notify "Soberano Greeter pendente" \
                "Não foi possível ativar a tela de login automaticamente. Rode 1x: soberano-setup-greeter" \
                "normal"
        fi
        return 0
    fi

    if [ ! -f "$marker" ] || [ "$(cat "$marker" 2>/dev/null)" != "$cur_rev" ]; then
        printf '%s\n' "$cur_rev" > "$marker" 2>/dev/null || true
        notify "Soberano Greeter Disponível" \
            "Sua tela de login ainda usa outro gerenciador. Atualize pelo Soberano Update em um terminal para ativar o Soberano Greeter automaticamente, ou rode: soberano-setup-greeter" \
            "normal"
    fi
}

# ------------------------------------------------------------------------------
# Dependências do projeto no update: repõe pacotes ausentes da mesma lista
# canônica do install.sh (scripts/soberano-deps-list.sh) via soberano-deps.sh.
# Provider-aware (respeita nvidia-580xx, rustup, jack2) e idempotente. Roda
# antes de compilar a suíte nativa para que headers/libs de build também existam.
# Sem elevação (timer em segundo plano), apenas avisa 1x por revisão.
# ------------------------------------------------------------------------------
ensure_system_dependencies() {
    [ "${SOBERANO_PROJECT_ONLY:-0}" = "1" ] && return 0
    local deps_sh="$DOTFILES_DIR/scripts/soberano-deps.sh"
    [ -f "$deps_sh" ] && [ -f "$DOTFILES_DIR/scripts/soberano-deps-list.sh" ] || return 0
    local missing_out=""
    missing_out="$(bash "$deps_sh" --check 2>/dev/null || true)"
    [ -n "$missing_out" ] || return 0

    local can_root=false
    update_can_elevate && can_root=true
    local marker="$STATE_DIR/deps-missing-noticed"
    local cur_rev
    cur_rev="$(git -C "$DOTFILES_DIR" rev-parse --short HEAD 2>/dev/null || echo 'v2')"

    if [ "$can_root" = true ]; then
        if [ -e /var/lib/pacman/db.lck ]; then
            log_event "ensure_system_dependencies: pacman ocupado; verificação adiada"
            return 0
        fi
        mkdir -p "$STATE_DIR/logs" 2>/dev/null || true
        local deps_log="$STATE_DIR/logs/deps-ensure.log"
        local rc=0
        if [ "$(id -u)" -eq 0 ] || sudo -n true 2>/dev/null; then
            bash "$deps_sh" --ensure --quiet >"$deps_log" 2>&1 || rc=$?
        else
            # TTY interativo: mantém o prompt do sudo visível ao usuário
            bash "$deps_sh" --ensure || rc=$?
        fi
        if [ "$rc" -eq 0 ]; then
            rm -f "$marker" 2>/dev/null || true
            log_event "ensure_system_dependencies: dependências do Soberano sincronizadas"
            if [ "$IS_TTY" = true ] && [ "$BACKGROUND" = false ]; then
                printf ':: Dependências do Soberano verificadas/instaladas.\n'
            fi
        else
            log_event "ensure_system_dependencies: falha rc=$rc (log: $deps_log)"
            if [ ! -f "$marker" ] || [ "$(cat "$marker" 2>/dev/null)" != "$cur_rev" ]; then
                printf '%s\n' "$cur_rev" > "$marker" 2>/dev/null || true
                notify "Dependências do Soberano pendentes" \
                    "Alguns pacotes do projeto não puderam ser instalados automaticamente. Rode 1x no terminal: soberano-deps.sh --ensure (ou veja ${deps_log})." \
                    "normal"
            fi
        fi
        return 0
    fi

    if [ ! -f "$marker" ] || [ "$(cat "$marker" 2>/dev/null)" != "$cur_rev" ]; then
        printf '%s\n' "$cur_rev" > "$marker" 2>/dev/null || true
        local preview
        preview="$(printf '%s\n' "$missing_out" | head -8 | paste -sd' ' -)"
        notify "Dependências do Soberano pendentes" \
            "Faltam pacotes do projeto (${preview}...). Atualize pelo terminal (soberano-update) ou rode: soberano-deps.sh --ensure" \
            "normal"
    fi
}

# ------------------------------------------------------------------------------
# Helpers root já ativos (GameMode/Energia e Modo Autônomo) defasados em relação
# aos binários em scripts/ são atualizados no próprio update quando há elevação,
# em vez de deixar só um aviso manual. Helpers ausentes/opt-out não são criados.
# ------------------------------------------------------------------------------
ensure_root_helpers() {
    update_can_elevate || return 0
    local run_root=()
    [ "$(id -u)" -eq 0 ] || run_root=(sudo)

    local power_src="$DOTFILES_DIR/scripts/soberano-power-rs"
    local power_helper="/usr/local/libexec/soberano-power-helper"
    local power_active=false
    if [ -x "$power_helper" ] && [ -x "$power_src" ]; then
        if [ "$(id -u)" -eq 0 ]; then
            [ -f /etc/sudoers.d/50-soberano-power ] && power_active=true
        elif timeout 2 sudo -n -l "$power_helper" --apply-hw balanced >/dev/null 2>&1; then
            power_active=true
        fi
        if [ "$power_active" = true ] && ! cmp -s "$power_helper" "$power_src" 2>/dev/null; then
            if "${run_root[@]}" "$power_src" --install-helper >/dev/null 2>&1; then
                log_event "ensure_root_helpers: helper GameMode/Energia atualizado"
            else
                log_event "ensure_root_helpers: falha ao atualizar helper GameMode/Energia"
            fi
        fi
    fi

    local sysup_src="$DOTFILES_DIR/scripts/soberano-sysup-rs"
    local sysup_helper="/usr/local/libexec/soberano-sysup-helper"
    local sysup_conf="/etc/soberano/sysup-auto.conf"
    if [ -x "$sysup_helper" ] && [ -x "$sysup_src" ] && [ -f "$sysup_conf" ] \
        && ! cmp -s "$sysup_helper" "$sysup_src" 2>/dev/null; then
        local target mode scope sched time
        _auto_conf_val() { sed -n "s/^$1=\"\\(.*\\)\"$/\\1/p" "$sysup_conf" 2>/dev/null | head -1; }
        target="$(_auto_conf_val TARGET_USER)"; [ -n "$target" ] || target="$USER"
        mode="$(_auto_conf_val MODE)"; [ -n "$mode" ] || mode="fast"
        scope="$(_auto_conf_val SCOPE)"; [ -n "$scope" ] || scope="desktop"
        sched="$(_auto_conf_val SCHEDULE)"; [ -n "$sched" ] || sched="daily"
        time="$(_auto_conf_val TIME)"; [ -n "$time" ] || time="04:00"
        if "${run_root[@]}" "$sysup_src" --install-auto-helper \
            --user "$target" --mode "$mode" --scope "$scope" --schedule "$sched" --time "$time" \
            >/dev/null 2>&1; then
            log_event "ensure_root_helpers: helper Modo Autônomo atualizado"
        else
            log_event "ensure_root_helpers: falha ao atualizar helper Modo Autônomo"
        fi
    fi
}

# Avisa (1x por revisão) ou sincroniza silenciosamente (com sudo -n) a sessão Wayland
# dedicada do Soberano Big Picture em /usr/share/wayland-sessions/ — independentemente
# de o usuário usar o Soberano Greeter ou outro gerenciador (tuigreet/SDDM/GDM).
check_bigpicture_session_notice() {
    local sess_bin="$DOTFILES_DIR/scripts/soberano-bigpicture-session"
    local sess_desktop="$DOTFILES_DIR/config/wayland-sessions/soberano-bigpicture.desktop"
    [ -f "$sess_bin" ] && [ -f "$sess_desktop" ] || return 0

    if [ -x /usr/local/bin/soberano-bigpicture-session ] \
        && [ -f /usr/share/wayland-sessions/soberano-bigpicture.desktop ] \
        && cmp -s "$sess_bin" /usr/local/bin/soberano-bigpicture-session 2>/dev/null \
        && cmp -s "$sess_desktop" /usr/share/wayland-sessions/soberano-bigpicture.desktop 2>/dev/null; then
        rm -f "$STATE_DIR/bigpicture-session-notice-rev" 2>/dev/null || true
        return 0
    fi

    if sudo -n true 2>/dev/null; then
        if sudo install -Dm755 -o root -g root "$sess_bin" /usr/local/bin/soberano-bigpicture-session 2>/dev/null \
            && sudo install -Dm644 -o root -g root "$sess_desktop" /usr/share/wayland-sessions/soberano-bigpicture.desktop 2>/dev/null; then
            rm -f "$STATE_DIR/bigpicture-session-notice-rev" 2>/dev/null || true
            return 0
        fi
    fi

    mkdir -p "$STATE_DIR" 2>/dev/null || true
    local marker="$STATE_DIR/bigpicture-session-notice-rev"
    local cur_rev
    cur_rev="$(git -C "$DOTFILES_DIR" rev-parse --short HEAD 2>/dev/null || echo 'v2')"
    if [ -f "$marker" ] && [ "$(cat "$marker" 2>/dev/null)" = "$cur_rev" ]; then
        return 0
    fi
    printf '%s\n' "$cur_rev" > "$marker"

    local cmd="soberano-setup-greeter --install-bigpicture-session"
    if [ -x "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" ] \
        && bash "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" --check 2>/dev/null; then
        cmd="soberano-setup-greeter"
    fi

    if [ "$IS_TTY" = true ]; then
        printf ':: Dica Big Picture (Console Puro): sessão dedicada ausente ou desatualizada em /usr/share/wayland-sessions/. Para instalar/atualizar (1 senha): %s\n' "$cmd"
    else
        notify "Big Picture: sessão dedicada pendente" \
            "A entrada Console Puro em /usr/share/wayland-sessions/ está ausente ou desatualizada. Rode 1x no terminal: ${cmd}" \
            "normal"
    fi
}

sync_symlinks_and_units() {
    mkdir -p "$CONFIG_DIR" "$CONFIG_DIR/systemd/user" "$HOME/.local/bin"
    chmod +x "$DOTFILES_DIR"/scripts/*.sh "$DOTFILES_DIR"/scripts/*-rs "$DOTFILES_DIR"/scripts/soberano-audiod "$DOTFILES_DIR"/scripts/soberano-polkitd "$DOTFILES_DIR"/scripts/*.so "$DOTFILES_DIR/tools/build.sh" 2>/dev/null || true

    # Ensure all config subdirectories are linked into ~/.config
    local configs=(hypr wayle matugen fuzzel kitty btop fastfetch fish swappy)
    for dir in "${configs[@]}"; do
        [ -d "$DOTFILES_DIR/config/$dir" ] || continue
        local target="${CONFIG_DIR}/${dir}"
        if [ -L "$target" ]; then
            if [ "$(readlink -f "$target" 2>/dev/null || true)" != "$(readlink -f "$DOTFILES_DIR/config/$dir")" ]; then
                ln -sfnT "$DOTFILES_DIR/config/$dir" "$target"
            fi
        elif [ ! -e "$target" ]; then
            ln -sfnT "$DOTFILES_DIR/config/$dir" "$target"
        fi
    done

    # Solta links que apontavam para diretórios ou scripts removidos do repo
    # (ex.: ~/.config/quickshell ou scripts antigos em ~/.local/bin).
    for dir in "$CONFIG_DIR" "$HOME/.local/bin"; do
        [ -d "$dir" ] || continue
        for link in "$dir"/*; do
            [ -L "$link" ] || continue
            [ -e "$link" ] && continue
            case "$(readlink "$link" 2>/dev/null || true)" in
                "$DOTFILES_DIR"/*) rm -f "$link" ;;
            esac
        done
    done

    # Ensure CLI & binary symlinks in ~/.local/bin stay current
    ln -sfn "$DOTFILES_DIR/scripts/soberano-update.sh" "$HOME/.local/bin/soberano-update"
    ln -sfn "$DOTFILES_DIR/scripts/soberano-doctor.sh" "$HOME/.local/bin/soberano-doctor" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-theme.sh" "$HOME/.local/bin/soberano-theme"
    ln -sfn "$DOTFILES_DIR/scripts/soberano-sound-ctl.sh" "$HOME/.local/bin/soberano-sounds" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-power-profile.sh" "$HOME/.local/bin/soberano-power-profile"
    ln -sfn "$DOTFILES_DIR/scripts/display-picker-rs" "$HOME/.local/bin/display-picker-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/display-picker-rs" "$HOME/.local/bin/soberano-monitors" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/display-picker-rs" "$HOME/.local/bin/monitor-select" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/wallpaper-picker-rs" "$HOME/.local/bin/wallpaper-picker-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-cockpit-bar-rs" "$HOME/.local/bin/soberano-cockpit-bar-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-draft-ruler-rs" "$HOME/.local/bin/soberano-draft-ruler-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-theme-hud-rs" "$HOME/.local/bin/soberano-theme-hud-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-theme-rs" "$HOME/.local/bin/soberano-theme-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-overview-rs" "$HOME/.local/bin/soberano-overview-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-keybinds-rs" "$HOME/.local/bin/soberano-keybinds-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-hardware-menu-rs" "$HOME/.local/bin/soberano-hardware-menu-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-wallpaper-watcher-rs" "$HOME/.local/bin/soberano-wallpaper-watcher-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-dashboard-rs" "$HOME/.local/bin/soberano-dashboard-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-dashboard-rs" "$HOME/.local/bin/soberano-dashboard" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-cursors-gen-rs" "$HOME/.local/bin/soberano-cursors-gen-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-sysup-rs" "$HOME/.local/bin/soberano-sysup-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-sysup-rs" "$HOME/.local/bin/soberano-sysup" 2>/dev/null || true
    mkdir -p "$HOME/.local/share/applications"
    cat > "$HOME/.local/share/applications/soberano-sysup.desktop" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Update
GenericName=Central de Atualizações
Comment=Atualizações do sistema e do projeto Soberano, compilação nativa e modo autônomo
Exec=${DOTFILES_DIR}/scripts/soberano-sysup-rs
Icon=system-software-update
Terminal=false
Categories=System;Settings;
Keywords=update;upgrade;sysup;pacman;aur;soberano;atualizar;autonomo;
DESKTOP_EOF
    ln -sfn "$DOTFILES_DIR/scripts/soberano-power-rs" "$HOME/.local/bin/soberano-power-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-power-rs" "$HOME/.local/bin/soberano-power" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-sounds-gen-rs" "$HOME/.local/bin/soberano-sounds-gen-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-sounds-gen-rs" "$HOME/.local/bin/soberano-sounds-gen" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-lock-rs" "$HOME/.local/bin/soberano-lock-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-lock-rs" "$HOME/.local/bin/soberano-lock" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-lock-rs" "$HOME/.local/bin/soberano-greeter" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" "$HOME/.local/bin/soberano-setup-greeter" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-overview-rs" "$HOME/.local/bin/soberano-switcher" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-launcher-rs" "$HOME/.local/bin/soberano-launcher-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-launcher-rs" "$HOME/.local/bin/soberano-launcher" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-shot-rs" "$HOME/.local/bin/soberano-shot-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-shot-rs" "$HOME/.local/bin/soberano-shot" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-polkit-rs" "$HOME/.local/bin/soberano-polkit-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-polkit-rs" "$HOME/.local/bin/soberano-polkit" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-polkitd" "$HOME/.local/bin/soberano-polkitd" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-session-rs" "$HOME/.local/bin/soberano-session-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-session-rs" "$HOME/.local/bin/soberano-session" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-bar-rs" "$HOME/.local/bin/soberano-bar-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-bar-rs" "$HOME/.local/bin/soberano-bar" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-files-rs" "$HOME/.local/bin/soberano-files-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-files-rs" "$HOME/.local/bin/soberano-files" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-welcome-rs" "$HOME/.local/bin/soberano-welcome-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-welcome-rs" "$HOME/.local/bin/soberano-welcome" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-bigpicture-rs" "$HOME/.local/bin/soberano-bigpicture-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-bigpicture-rs" "$HOME/.local/bin/soberano-bigpicture" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-bigpicture-session" "$HOME/.local/bin/soberano-bigpicture-session" 2>/dev/null || true
    mkdir -p "$HOME/.local/share/applications" 2>/dev/null || true
    cat > "$HOME/.local/share/applications/soberano-bigpicture.desktop" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Big Picture
GenericName=Modo Console 10-foot Steam
Comment=Interface de console nativa em Rust + GTK4 com suporte a controle, 4 layouts, 12 materiais e Modo Console Puro
Exec=${DOTFILES_DIR}/scripts/soberano-bigpicture-rs
Icon=input-gaming
Terminal=false
Categories=Game;Amusement;
Keywords=bigpicture;console;steam;jogos;games;gamepad;controle;soberano;
DESKTOP_EOF
    cat > "$HOME/.local/share/applications/soberano-welcome.desktop" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Welcome
GenericName=Apresentação do Sistema
Comment=Tour interativo do projeto Soberano, arquitetura de pastas e atalhos essenciais
Exec=${DOTFILES_DIR}/scripts/soberano-welcome-rs
Icon=help-about
Terminal=false
Categories=System;Documentation;Settings;
Keywords=welcome;boas-vindas;tour;apresentacao;pastas;arquitetura;guia;soberano;beastie;
DESKTOP_EOF
    cat > "$HOME/.local/share/applications/soberano-files.desktop" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Files
GenericName=Gerenciador de Arquivos
Comment=Gerenciador de arquivos nativo em Rust + GTK4 do projeto Soberano
Exec=${DOTFILES_DIR}/scripts/soberano-files-rs %U
Icon=system-file-manager
Terminal=false
Categories=System;FileTools;FileManager;
MimeType=inode/directory;
Keywords=arquivos;pastas;files;explorer;nemo;soberano;
DESKTOP_EOF
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
    fi
    if command -v xdg-mime >/dev/null 2>&1; then
        local _cur_fm
        _cur_fm="$(xdg-mime query default inode/directory 2>/dev/null || true)"
        if [ -z "$_cur_fm" ] || [ "$_cur_fm" = "kitty-open.desktop" ] || [ "$_cur_fm" = "nemo.desktop" ]; then
            xdg-mime default soberano-files.desktop inode/directory >/dev/null 2>&1 || true
        fi
    fi
    ln -sfn "$DOTFILES_DIR/scripts/soberano-audiod-rs" "$HOME/.local/bin/soberano-audiod-rs" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-audiod" "$HOME/.local/bin/soberano-audiod" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-audiod-rs" "$HOME/.local/bin/soberano-audio" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-sysup-run.sh" "$HOME/.local/bin/soberano-sysup-run" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-overview.sh" "$HOME/.local/bin/soberano-overview" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-cleanup-quickshell.sh" "$HOME/.local/bin/soberano-cleanup-quickshell" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-cleanup-legacy.sh" "$HOME/.local/bin/soberano-cleanup-legacy" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-cleanup-orphans.sh" "$HOME/.local/bin/soberano-cleanup-orphans" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-migrate.sh" "$HOME/.local/bin/soberano-migrate" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" "$HOME/.local/bin/soberano-steam-feature" 2>/dev/null || true
    if [ -x "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" ]; then
        bash "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" apply 2>/dev/null || true
    fi
    ln -sfn "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" "$HOME/.local/bin/soberano-eac-feature" 2>/dev/null || true
    if [ -x "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" ]; then
        bash "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" apply 2>/dev/null || true
    fi
    ln -sfn "$DOTFILES_DIR/scripts/soberano-livewallpaper.sh" "$HOME/.local/bin/soberano-livewallpaper" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-livewallpaper.sh" "$HOME/.local/bin/livewallpaper" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/soberano-hardware-menu-rs" "$HOME/.local/bin/soberano-hardware-menu" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/ScreenShot.sh" "$HOME/.local/bin/soberano-screenshot" 2>/dev/null || true
    ln -sfn "$DOTFILES_DIR/scripts/ScreenShot.sh" "$HOME/.local/bin/screenshot" 2>/dev/null || true

    # Sync updated systemd user units (including drop-ins like wayle.service.d/*.conf)
    local unit_updated=false
    if [ -d "$DOTFILES_DIR/config/systemd/user" ]; then
        while IFS= read -r -d '' unit; do
            local rel_unit="${unit#"$DOTFILES_DIR/config/systemd/user/"}"
            local dst="$CONFIG_DIR/systemd/user/$rel_unit"
            local dst_dir tmp_unit
            dst_dir="$(dirname "$dst")"
            mkdir -p "$dst_dir"
            tmp_unit="$(mktemp "${dst_dir}/.soberano-unit.XXXXXX")"
            if sed "s|%h/dotfiles|${DOTFILES_DIR}|g" "$unit" > "$tmp_unit" && [ -s "$tmp_unit" ]; then
                chmod 0644 "$tmp_unit" 2>/dev/null || true
                # Atomic rename avoids following/overwriting symlinks into the repo
                if [ ! -f "$dst" ] || [ -L "$dst" ] || ! cmp -s "$tmp_unit" "$dst"; then
                    mv -f "$tmp_unit" "$dst"
                    unit_updated=true
                else
                    rm -f "$tmp_unit"
                fi
            else
                rm -f "$tmp_unit"
            fi
        done < <(find "$DOTFILES_DIR/config/systemd/user" -type f -print0)
    fi

    if [ "$unit_updated" = true ] && command -v systemctl >/dev/null 2>&1; then
        systemctl --user daemon-reload 2>/dev/null || true
    fi

    local pw_src="$DOTFILES_DIR/config/pipewire/pipewire.conf.d/50-soberano-lowlatency.conf"
    local pw_dst="$CONFIG_DIR/pipewire/pipewire.conf.d/50-soberano-lowlatency.conf"
    if [ -f "$pw_src" ]; then
        local pw_dir tmp_pw
        pw_dir="$CONFIG_DIR/pipewire/pipewire.conf.d"
        mkdir -p "$pw_dir" 2>/dev/null || true
        if [ ! -f "$pw_dst" ] || [ -L "$pw_dst" ] || ! cmp -s "$pw_src" "$pw_dst"; then
            tmp_pw="$(mktemp "${pw_dir}/.50-soberano-lowlatency.XXXXXX")"
            if cp "$pw_src" "$tmp_pw" && [ -s "$tmp_pw" ]; then
                chmod 0644 "$tmp_pw" 2>/dev/null || true
                mv -f "$tmp_pw" "$pw_dst"
                if command -v systemctl >/dev/null 2>&1 && systemctl --user is-active --quiet pipewire.service 2>/dev/null; then
                    systemctl --user try-restart pipewire.service >/dev/null 2>&1 || true
                    systemctl --user try-restart pipewire-pulse.service >/dev/null 2>&1 || true
                    systemctl --user try-restart wireplumber.service >/dev/null 2>&1 || true
                fi
            else
                rm -f "$tmp_pw"
            fi
        fi
    fi

    if [ -x "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" ]; then
        bash "$DOTFILES_DIR/scripts/soberano-setup-greeter.sh" --sync-only 2>/dev/null || true
    fi

    ensure_gtk_and_mime_defaults
}

RUNTIME_FILES=(
    "config/btop/btop.conf"
    "config/btop/themes/matugen.theme"
    "config/fish/fish_variables"
    "config/fuzzel/colors.ini"
    "config/fuzzel/fuzzel.ini"
    "config/hypr/config/animations.lua"
    "config/hypr/config/colors_dynamic.lua"
    "config/hypr/config/gaps_dynamic.lua"
    "config/hypr/config/monitors.lua"
    "config/hypr/config/hardware.lua"
    "config/kitty/kitty.conf"
    "config/kitty/themes/matugen.conf"
    "config/wayle/config.toml"
    "config/wayle/styles/index.scss"
)
LOCAL_BINARIES=(
    "scripts/display-picker-rs"
    "scripts/wallpaper-picker-rs"
    "scripts/libsoberano_lwe_mouse.so"
    "scripts/soberano-bar-rs"
    "scripts/soberano-cockpit-bar-rs"
    "scripts/soberano-draft-ruler-rs"
    "scripts/soberano-theme-hud-rs"
    "scripts/soberano-theme-rs"
    "scripts/soberano-overview-rs"
    "scripts/soberano-soundd-rs"
    "scripts/soberano-keybinds-rs"
    "scripts/soberano-hardware-menu-rs"
    "scripts/soberano-wallpaper-watcher-rs"
    "scripts/soberano-dashboard-rs"
    "scripts/soberano-cursors-gen-rs"
    "scripts/soberano-sysup-rs"
    "scripts/soberano-power-rs"
    "scripts/soberano-sounds-gen-rs"
    "scripts/soberano-lock-rs"
    "scripts/soberano-audiod-rs"
    "scripts/soberano-audiod"
    "scripts/soberano-launcher-rs"
    "scripts/soberano-shot-rs"
    "scripts/soberano-polkit-rs"
    "scripts/soberano-polkitd"
    "scripts/soberano-session-rs"
    "scripts/soberano-files-rs"
    "scripts/soberano-welcome-rs"
    "scripts/soberano-bigpicture-rs"
    "scripts/soberano-steam-rs"
    "scripts/soberano-eac-sandbox"
    "scripts/soberano-eac-helper"
)
BACKED_UP_RUNTIME=()

runtime_backup_meta_get() {
    local key="$1"
    [ -f "$BACKUP_DIR/meta" ] || return 0
    sed -n "s/^${key}=//p" "$BACKUP_DIR/meta" 2>/dev/null | tail -n1
}

runtime_backup_meta_set() {
    local key="$1" val="$2" tmp
    mkdir -p "$BACKUP_DIR" 2>/dev/null || return 0
    tmp="$BACKUP_DIR/meta.tmp.$$"
    if [ -f "$BACKUP_DIR/meta" ]; then
        grep -v "^${key}=" "$BACKUP_DIR/meta" > "$tmp" 2>/dev/null || true
    else
        : > "$tmp"
    fi
    printf '%s=%s\n' "$key" "$val" >> "$tmp"
    mv -f "$tmp" "$BACKUP_DIR/meta" 2>/dev/null || rm -f "$tmp"
}

runtime_backup_meta_del() {
    local key="$1" tmp
    [ -f "$BACKUP_DIR/meta" ] || return 0
    tmp="$BACKUP_DIR/meta.tmp.$$"
    grep -v "^${key}=" "$BACKUP_DIR/meta" > "$tmp" 2>/dev/null || true
    mv -f "$tmp" "$BACKUP_DIR/meta" 2>/dev/null || rm -f "$tmp"
}

load_runtime_backup_list() {
    BACKED_UP_RUNTIME=()
    [ -f "$BACKUP_DIR/files.list" ] || return 0
    mapfile -t BACKED_UP_RUNTIME < "$BACKUP_DIR/files.list"
}

restore_runtime_backups() {
    local changed_files="${1:-}"
    local wayle_upstream_changed=false
    if [ ${#BACKED_UP_RUNTIME[@]} -eq 0 ] && [ -f "$BACKUP_DIR/files.list" ]; then
        load_runtime_backup_list
    fi
    if printf '%s\n' "$changed_files" | grep -qx "config/wayle/config.toml"; then
        wayle_upstream_changed=true
    fi

    for rel in "${BACKED_UP_RUNTIME[@]}"; do
        [ -n "$rel" ] || continue
        [ -f "$BACKUP_DIR/$rel" ] || continue

        # Skip restoring precompiled binaries if their Rust crate, binary, or shared style lib changed upstream
        case "$rel" in
            scripts/*-rs)
                _crate_name="${rel#scripts/}"
                if printf '%s\n' "$changed_files" | grep -qE "^(tools/${_crate_name}/|scripts/${_crate_name}$)"; then
                    continue
                fi
                if grep -q 'soberano-theme-style' "$DOTFILES_DIR/tools/${_crate_name}/Cargo.toml" 2>/dev/null \
                    && printf '%s\n' "$changed_files" | grep -q "^tools/soberano-theme-style/"; then
                    continue
                fi
                ;;
            scripts/soberano-audiod)
                if printf '%s\n' "$changed_files" | grep -qE "^(tools/soberano-audiod-rs/|scripts/soberano-audiod$)"; then
                    continue
                fi
                ;;
            scripts/soberano-polkitd)
                if printf '%s\n' "$changed_files" | grep -qE "^(tools/soberano-polkit-rs/|scripts/soberano-polkitd$)"; then
                    continue
                fi
                ;;
            scripts/soberano-eac-sandbox|scripts/soberano-eac-helper)
                if printf '%s\n' "$changed_files" | grep -qE "^(tools/soberano-eac-sandbox/|tools/soberano-theme-style/|scripts/soberano-eac-(sandbox|helper)$)"; then
                    continue
                fi
                ;;
            scripts/libsoberano_lwe_mouse.so)
                if printf '%s\n' "$changed_files" | grep -qE "^(tools/soberano-lwe-mouse-shim/|scripts/libsoberano_lwe_mouse\.so$)"; then
                    continue
                fi
                ;;
        esac

        if [ "$rel" = "config/wayle/config.toml" ] && [ "$wayle_upstream_changed" = true ] && [ -f "$DOTFILES_DIR/config/wayle/config.toml" ]; then
            # Keep new upstream Wayle schema/modules while preserving client wallpaper, theme & location (pure awk, zero Python)
            _tmp_wayle=$(mktemp)
            if awk -v dotfiles_dir="$DOTFILES_DIR" '
                NR == FNR {
                    if ($0 ~ /^(wallpaper|cycling-directory|matugen-scheme|theming-monitor|location|icon-override)[[:space:]]*=[[:space:]]*"[^"]*"/) {
                        split($0, a, "="); k = a[1]; gsub(/[[:space:]]/, "", k)
                        if (!(k in saved)) saved[k] = $0
                    } else if ($0 ~ /^matugen-contrast[[:space:]]*=[[:space:]]*-?[0-9.]+/) {
                        if (!("matugen-contrast" in saved)) saved["matugen-contrast"] = $0
                    } else if ($0 ~ /^matugen-light[[:space:]]*=[[:space:]]*(true|false)/) {
                        if (!("matugen-light" in saved)) saved["matugen-light"] = $0
                    }
                    next
                }
                {
                    line = $0
                    if (line ~ /^(wallpaper|cycling-directory|matugen-scheme|theming-monitor|location|icon-override)[[:space:]]*=[[:space:]]*"[^"]*"/) {
                        split(line, a, "="); k = a[1]; gsub(/[[:space:]]/, "", k)
                        if ((k in saved) && !(k in done)) { line = saved[k]; done[k] = 1 }
                    } else if (line ~ /^matugen-contrast[[:space:]]*=[[:space:]]*-?[0-9.]+/) {
                        if (("matugen-contrast" in saved) && !("matugen-contrast" in done)) { line = saved["matugen-contrast"]; done["matugen-contrast"] = 1 }
                    } else if (line ~ /^matugen-light[[:space:]]*=[[:space:]]*(true|false)/) {
                        if (("matugen-light" in saved) && !("matugen-light" in done)) { line = saved["matugen-light"]; done["matugen-light"] = 1 }
                    }
                    gsub(/\/home\/[^\/"]*\/dotfiles/, dotfiles_dir, line)
                    print line
                }
            ' "$BACKUP_DIR/config/wayle/config.toml" "$DOTFILES_DIR/config/wayle/config.toml" > "$_tmp_wayle" && [ -s "$_tmp_wayle" ]; then
                mv -f "$_tmp_wayle" "$DOTFILES_DIR/config/wayle/config.toml"
            else
                rm -f "$_tmp_wayle"
            fi
            continue
        fi

        if [ "$rel" = "config/fuzzel/fuzzel.ini" ] && printf '%s\n' "$changed_files" | grep -qx "config/fuzzel/fuzzel.ini" && [ -f "$DOTFILES_DIR/config/fuzzel/fuzzel.ini" ]; then
            _old_ico=$(sed -n 's/^icon-theme=\(.*\)$/\1/p' "$BACKUP_DIR/config/fuzzel/fuzzel.ini" | head -1)
            if [ -n "$_old_ico" ]; then
                sed -i "s/^icon-theme=.*/icon-theme=${_old_ico}/" "$DOTFILES_DIR/config/fuzzel/fuzzel.ini" 2>/dev/null || true
            fi
            continue
        fi

        if [ "$rel" = "config/wayle/styles/index.scss" ] && printf '%s\n' "$changed_files" | grep -qE "^(config/wayle/|scripts/WayleBarPresetSelect\.sh$|scripts/soberano-theme-rs$|tools/soberano-theme-rs/)"; then
            continue
        fi

        mkdir -p "$DOTFILES_DIR/$(dirname "$rel")"
        # Substituição atômica via rename(2): evita ETXTBUSY ("Área de texto ocupada")
        # quando o arquivo restaurado é um binário Rust atualmente em execução (ex.: HUD/soundd).
        _tmp_restore="${DOTFILES_DIR}/${rel}.soberano-tmp.$$"
        cp -a "$BACKUP_DIR/$rel" "$_tmp_restore" && mv -f "$_tmp_restore" "$DOTFILES_DIR/$rel"
    done
}

pop_pending_stash() {
    local changed_files="${1:-}" stash_hash top_hash
    stash_hash="$(runtime_backup_meta_get STASH_HASH)"
    [ -n "$stash_hash" ] || return 0
    top_hash="$(git -C "$DOTFILES_DIR" stash list --format='%H' 2>/dev/null | head -n1 || true)"
    if [ "$top_hash" = "$stash_hash" ]; then
        if ! git -C "$DOTFILES_DIR" stash pop --quiet 2>/dev/null; then
            STASH_CONFLICT=true
            git -C "$DOTFILES_DIR" reset --hard HEAD --quiet 2>/dev/null || true
            restore_runtime_backups "$changed_files"
            runtime_backup_meta_set STASH_CONFLICT 1
        fi
    fi
    runtime_backup_meta_del STASH_HASH
}

recover_abandoned_update_backup() {
    [ -d "$BACKUP_DIR" ] || return 0
    if [ -f "$BACKUP_DIR/files.list" ]; then
        log_event "recovering interrupted update backup at ${BACKUP_DIR}"
        load_runtime_backup_list
        restore_runtime_backups ""
        pop_pending_stash ""
    fi
    rm -f "$PENDING_MARKER" 2>/dev/null || true
    rm -rf "$BACKUP_DIR" 2>/dev/null || true
}

if [ "$REPAIR_LOCAL" = true ]; then
    sync_symlinks_and_units
    exit 0
fi

# Single-instance lock (prevents systemd timer / Wayle click / CLI collisions)
LOCK_FILE="${XDG_RUNTIME_DIR:-/tmp}/soberano-update.lock"
exec 9>"$LOCK_FILE"
if ! flock -n 9; then
    [ "$IS_TTY" = true ] && printf ":: Outra atualização do Soberano já está em andamento.\n"
    exit 0
fi

export GIT_TERMINAL_PROMPT=0

# 1. Verify Git Repository & Connectivity
if [ ! -d "$DOTFILES_DIR/.git" ]; then
    notify "Soberano" "Erro: Diretório $DOTFILES_DIR não é um repositório git." "critical"
    exit 1
fi

if [ "$RESUME" = false ]; then
    notify "Soberano" "Verificando atualizações no GitHub..." "low"

    if ! curl -fsS --head --request GET https://github.com --max-time 4 >/dev/null 2>&1; then
        notify "Soberano" "Sem conexão ou GitHub inacessível no momento." "low"
        exit 0
    fi
fi

cd "$DOTFILES_DIR"

# Recover from any aborted prior rebase/merge state
if [ -d ".git/rebase-merge" ] || [ -d ".git/rebase-apply" ]; then
    git rebase --abort 2>/dev/null || true
fi
if [ -f ".git/MERGE_HEAD" ]; then
    git merge --abort 2>/dev/null || true
fi

recover_unmerged_tree

if [ "$RESUME" = false ] && [ -x "$DOTFILES_DIR/scripts/soberano-doctor.sh" ]; then
    if ! bash "$DOTFILES_DIR/scripts/soberano-doctor.sh" --preflight-dotfiles --quiet; then
        log_event "ABORT preflight-dotfiles failed"
        notify "Soberano" "Pré-voo bloqueou a atualização (espaço em disco ou lock Git). Rode 'soberano-doctor'." "critical"
        exit 1
    fi
fi

BRANCH=$(git symbolic-ref --short HEAD 2>/dev/null || echo "")
if [ -z "$BRANCH" ]; then
    notify "Soberano" "Repositório em detached HEAD; atualização automática ignorada." "normal"
    exit 0
fi

# 2. Fetch Remote Changes
if [ "$RESUME" = false ]; then
    git -c gc.auto=0 fetch origin "$BRANCH" --quiet 2>/dev/null || exit 0
    REMOTE=$(git rev-parse "origin/$BRANCH" 2>/dev/null || true)

    if [ -z "$REMOTE" ]; then
        notify "Soberano" "Não foi possível contactar origin/$BRANCH." "low"
        exit 0
    fi

    BEHIND=$(git rev-list --count "HEAD..origin/$BRANCH" 2>/dev/null || echo "0")

    if [ "$BEHIND" -eq 0 ]; then
        SHORT_LOCAL=$(git rev-parse --short HEAD 2>/dev/null || echo "ok")
        if [ -f "$PENDING_MARKER" ]; then
            PEND_FROM="$(tr -d '[:space:]' < "$PENDING_MARKER" 2>/dev/null || true)"
            log_event "resuming interrupted post_pull from ${PEND_FROM:-HEAD}"
            RESUME_ARGS=("--resume=${PEND_FROM:-$(git rev-parse HEAD)}")
            [ "$BACKGROUND" = true ] && RESUME_ARGS+=("--background")
            exec bash "$SCRIPT_PATH" "${RESUME_ARGS[@]}"
        fi
        # Auto-recuperação barata e idempotente caso um update anterior tenha sido interrompido
        recover_abandoned_update_backup
        sync_symlinks_and_units
        if [ "$BACKGROUND" = false ] && [ -x "$DOTFILES_DIR/scripts/soberano-theme-rs" ]; then
            "$DOTFILES_DIR/scripts/soberano-theme-rs" store upgrade --quiet 2>/dev/null || true
        fi
        run_migrations
        offer_legacy_retirement
        ensure_greeter_login
        ensure_system_dependencies
        ensure_root_helpers
        check_power_helper_notice
        check_sysup_helper_notice
        check_bigpicture_session_notice
        check_system_updates_notice
        record_last_good_rev || true
        log_event "up-to-date (${SHORT_LOCAL})"
        notify "Soberano" "✓ Seu sistema já está na versão mais recente (${SHORT_LOCAL})." "low"
        exit 0
    fi
fi

# 3. Backup Runtime / Machine-Specific State Before Pulling
if [ "$RESUME" = false ]; then
    notify "Atualização Detectada" "Aplicando ${BEHIND} atualização(ões) do Soberano..." "normal"
fi

BACKED_UP_RUNTIME=()
STASHED=false
STASH_CONFLICT=false
if [ "$RESUME" = false ]; then
    # Recupera qualquer backup durável deixado por um update interrompido antes de refazer o snapshot.
    recover_abandoned_update_backup
    # Cópia durável das edições do cliente antes de qualquer checkout/stash.
    backup_tracked_edits

    rm -rf "$BACKUP_DIR"
    mkdir -p "$BACKUP_DIR"
    : > "$BACKUP_DIR/files.list"

    for rel in "${RUNTIME_FILES[@]}" "${LOCAL_BINARIES[@]}"; do
        if git ls-files --error-unmatch "$rel" >/dev/null 2>&1; then
            if [ -f "$DOTFILES_DIR/$rel" ] && ! git diff --quiet HEAD -- "$rel" 2>/dev/null; then
                mkdir -p "$BACKUP_DIR/$(dirname "$rel")"
                cp -a "$DOTFILES_DIR/$rel" "$BACKUP_DIR/$rel"
                printf '%s\n' "$rel" >> "$BACKUP_DIR/files.list"
                BACKED_UP_RUNTIME+=("$rel")
                git checkout -- "$rel" 2>/dev/null || true
            fi
        fi
    done

    # Stash only remaining non-runtime local modifications (if any)
    BEFORE_STASH=$(git rev-parse -q --verify refs/stash 2>/dev/null || echo "")
    if ! git diff-index --quiet HEAD -- 2>/dev/null; then
        git stash push -m "soberano-auto-update" --quiet 2>/dev/null || true
        AFTER_STASH=$(git rev-parse -q --verify refs/stash 2>/dev/null || echo "")
        if [ "$BEFORE_STASH" != "$AFTER_STASH" ]; then
            STASHED=true
            runtime_backup_meta_set STASH_HASH "$AFTER_STASH"
        fi
    fi
fi

# 4. Pull Upstream Updates
# A cauda pós-pull vive em post_pull(), definida abaixo: o caminho de re-exec
# (updater novo chegou no pull) e o caminho normal chamam a mesma sequência.

post_pull() {
    # Fix permissions
    chmod +x "$DOTFILES_DIR"/scripts/*.sh "$DOTFILES_DIR"/scripts/*-rs "$DOTFILES_DIR"/scripts/soberano-audiod "$DOTFILES_DIR"/scripts/soberano-polkitd "$DOTFILES_DIR"/scripts/*.so "$DOTFILES_DIR/tools/build.sh" 2>/dev/null || true

    # Respeita o perfil escolhido na instalação ou no Soberano Update (binary vs partial vs source).
    # Em modo binary/fast, binários pré-compilados recém-puxados no git pull que já
    # passam no teste --help (portáveis / sem SIGILL) não precisam ser recompilados.
    # Em modo partial/aur ou source, qualquer crate Rust alterada é compilada nativamente na CPU.
    local build_mode="binary"
    if [ -n "${SOBERANO_BUILD_MODE_OVERRIDE:-}" ]; then
        case "$SOBERANO_BUILD_MODE_OVERRIDE" in
            source)      build_mode="source" ;;
            partial|aur) build_mode="partial" ;;
            binary|fast) build_mode="binary" ;;
        esac
    elif [ -f "$CONFIG_DIR/soberano/system.conf" ]; then
        local bm_line dm_line
        bm_line="$(grep -m1 '^BUILD_MODE=' "$CONFIG_DIR/soberano/system.conf" 2>/dev/null | cut -d= -f2 | tr -d '"' || true)"
        dm_line="$(grep -m1 '^SYSUP_DEFAULT_MODE=' "$CONFIG_DIR/soberano/system.conf" 2>/dev/null | cut -d= -f2 | tr -d '"' || true)"
        case "$bm_line" in
            source)          build_mode="source" ;;
            partial|aur)     build_mode="partial" ;;
            binary|fast)     build_mode="binary" ;;
            *)
                case "$dm_line" in
                    source)  build_mode="source" ;;
                    aur)     build_mode="partial" ;;
                esac
                ;;
        esac
    elif [ -f "$CONFIG_DIR/soberano/build-profile.env" ]; then
        local bm_line
        bm_line="$(grep -m1 '^BUILD_MODE=' "$CONFIG_DIR/soberano/build-profile.env" 2>/dev/null | cut -d= -f2 | tr -d '"' || true)"
        case "$bm_line" in
            source)      build_mode="source" ;;
            partial|aur) build_mode="partial" ;;
        esac
    fi

    # 0. Optional modules one-time opt-in check (persisted in features.conf — NEVER asks again)
    local _steam_enabled=false
    if [ -x "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" ]; then
        if [ "$BACKGROUND" = true ]; then
            SOBERANO_NONINTERACTIVE=1 bash "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" prompt-once >/dev/null 2>&1 || true
        else
            bash "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" prompt-once || true
        fi
        if bash "$DOTFILES_DIR/scripts/soberano-steam-feature.sh" is-enabled 2>/dev/null; then
            _steam_enabled=true
        fi
    fi

    local _eac_enabled=false
    if [ -x "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" ]; then
        if [ "$BACKGROUND" = true ]; then
            SOBERANO_NONINTERACTIVE=1 bash "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" prompt-once >/dev/null 2>&1 || true
        else
            bash "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" prompt-once || true
        fi
        if bash "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" is-enabled 2>/dev/null; then
            _eac_enabled=true
        fi
    fi

    # 0-bis. Repõe dependências de sistema ausentes antes de compilar/instalar
    # (fonte canônica compartilhada com install.sh; roda após o pull, já com o script novo).
    ensure_system_dependencies

    # 1. Selectively compile changed/missing/broken Rust crates FIRST so newly linked
    # tools and preset HUD daemons already run native code before restarting desktop UI.
    CRATES_TO_BUILD=()
    _CANDIDATE_CRATES=(wallpaper-picker-rs display-picker-rs soberano-cockpit-bar-rs soberano-draft-ruler-rs soberano-theme-hud-rs soberano-theme-rs soberano-overview-rs soberano-soundd-rs soberano-keybinds-rs soberano-hardware-menu-rs soberano-wallpaper-watcher-rs soberano-dashboard-rs soberano-cursors-gen-rs soberano-sysup-rs soberano-power-rs soberano-sounds-gen-rs soberano-lock-rs soberano-audiod-rs soberano-launcher-rs soberano-shot-rs soberano-polkit-rs soberano-session-rs soberano-bar-rs soberano-files-rs soberano-welcome-rs soberano-bigpicture-rs)
    if [ "$_steam_enabled" = true ]; then
        _CANDIDATE_CRATES+=(soberano-steam-rs)
    fi
    if [ "$_eac_enabled" = true ]; then
        _CANDIDATE_CRATES+=(soberano-eac-sandbox)
    fi
    for crate in "${_CANDIDATE_CRATES[@]}"; do
        bin_path="$DOTFILES_DIR/scripts/$crate"
        rc=0
        if [ -x "$bin_path" ]; then
            WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$bin_path" --help >/dev/null 2>&1 || rc=$?
        else
            rc=127
        fi
        _bin_broken=false
        if [ "$rc" -eq 126 ] || [ "$rc" -eq 127 ] || [ "$rc" -eq 132 ] || [ "$rc" -eq 139 ]; then
            _bin_broken=true
        fi
        # soberano-audiod-rs ships a companion headless daemon binary (`scripts/soberano-audiod`)
        if [ "$crate" = "soberano-audiod-rs" ] && [ "$_bin_broken" = false ]; then
            _daemon_bin="$DOTFILES_DIR/scripts/soberano-audiod"
            _drc=0
            if [ -x "$_daemon_bin" ]; then
                WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$_daemon_bin" --help >/dev/null 2>&1 || _drc=$?
            else
                _drc=127
            fi
            if [ "$_drc" -eq 126 ] || [ "$_drc" -eq 127 ] || [ "$_drc" -eq 132 ] || [ "$_drc" -eq 139 ]; then
                _bin_broken=true
            fi
        fi
        # soberano-polkit-rs ships a companion headless daemon binary (`scripts/soberano-polkitd`)
        if [ "$crate" = "soberano-polkit-rs" ] && [ "$_bin_broken" = false ]; then
            _pdaemon_bin="$DOTFILES_DIR/scripts/soberano-polkitd"
            _prc=0
            if [ -x "$_pdaemon_bin" ]; then
                WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$_pdaemon_bin" --version >/dev/null 2>&1 || _prc=$?
            else
                _prc=127
            fi
            if [ "$_prc" -eq 126 ] || [ "$_prc" -eq 127 ] || [ "$_prc" -eq 132 ] || [ "$_prc" -eq 139 ]; then
                _bin_broken=true
            fi
        fi
        # soberano-eac-sandbox ships a companion privileged helper binary (`scripts/soberano-eac-helper`)
        if [ "$crate" = "soberano-eac-sandbox" ] && [ "$_bin_broken" = false ]; then
            _ehelper_bin="$DOTFILES_DIR/scripts/soberano-eac-helper"
            _erc=0
            if [ -x "$_ehelper_bin" ]; then
                WAYLAND_DISPLAY="" DISPLAY="" timeout 1 "$_ehelper_bin" --help >/dev/null 2>&1 || _erc=$?
            else
                _erc=127
            fi
            if [ "$_erc" -eq 126 ] || [ "$_erc" -eq 127 ] || [ "$_erc" -eq 132 ] || [ "$_erc" -eq 139 ]; then
                _bin_broken=true
            fi
        fi
        _needs_theme_style=false
        if grep -q 'soberano-theme-style' "$DOTFILES_DIR/tools/$crate/Cargo.toml" 2>/dev/null && printf '%s\n' "$CHANGED_FILES" | grep -q "^tools/soberano-theme-style/"; then
            _needs_theme_style=true
        fi
        _src_changed=false
        if printf '%s\n' "$CHANGED_FILES" | grep -q "^tools/$crate/" || [ "$_needs_theme_style" = true ]; then
            _src_changed=true
        fi
        _prebuilt_arrived=false
        if [ "$crate" = "soberano-audiod-rs" ]; then
            # The companion headless daemon can be bit-identical across patch releases;
            # the GUI binary alone changing still means prebuilt artifacts arrived.
            # Missing/broken companion files were already caught by _bin_broken above.
            if printf '%s\n' "$CHANGED_FILES" | grep -qE "^scripts/soberano-audiod(-rs)?$"; then
                _prebuilt_arrived=true
            fi
        elif [ "$crate" = "soberano-polkit-rs" ]; then
            # Same split-binary rule as soberano-audiod-rs: GUI dialog or headless
            # daemon changing independently is enough when both current files work.
            if printf '%s\n' "$CHANGED_FILES" | grep -qE "^scripts/soberano-polkit(d|-rs)$"; then
                _prebuilt_arrived=true
            fi
        elif [ "$crate" = "soberano-eac-sandbox" ]; then
            if printf '%s\n' "$CHANGED_FILES" | grep -qE "^scripts/soberano-eac-(sandbox|helper)$"; then
                _prebuilt_arrived=true
            fi
        elif printf '%s\n' "$CHANGED_FILES" | grep -q "^scripts/$crate$"; then
            _prebuilt_arrived=true
        fi

        if [ "$_bin_broken" = true ]; then
            CRATES_TO_BUILD+=("$crate")
        elif [ "$_src_changed" = true ]; then
            if [ "$build_mode" != "binary" ] || [ "$_prebuilt_arrived" = false ]; then
                CRATES_TO_BUILD+=("$crate")
            fi
        elif [ "$build_mode" != "binary" ] && [ "$_prebuilt_arrived" = true ]; then
            # git pull overwrote the local native binary with a portable x86-64 binary; rebuild natively
            CRATES_TO_BUILD+=("$crate")
        fi
    done

    # Also ensure the Hyprland live-wallpaper mouse shim (.so) stays healthy/updated
    if [ -d "$DOTFILES_DIR/tools/soberano-lwe-mouse-shim" ]; then
        if [ ! -s "$DOTFILES_DIR/scripts/libsoberano_lwe_mouse.so" ]; then
            CRATES_TO_BUILD+=("soberano-lwe-mouse-shim")
        elif printf '%s\n' "$CHANGED_FILES" | grep -q "^tools/soberano-lwe-mouse-shim/"; then
            if [ "$build_mode" != "binary" ] || ! printf '%s\n' "$CHANGED_FILES" | grep -q "^scripts/libsoberano_lwe_mouse.so$"; then
                CRATES_TO_BUILD+=("soberano-lwe-mouse-shim")
            fi
        elif [ "$build_mode" != "binary" ] && printf '%s\n' "$CHANGED_FILES" | grep -q "^scripts/libsoberano_lwe_mouse.so$"; then
            CRATES_TO_BUILD+=("soberano-lwe-mouse-shim")
        fi
    fi

    local _native_build_failed=false
    if [ ${#CRATES_TO_BUILD[@]} -gt 0 ] && [ -f "$DOTFILES_DIR/tools/build.sh" ]; then
        ONLY_ARG=$(IFS=','; echo "${CRATES_TO_BUILD[*]}")
        _native_build_log="$STATE_DIR/last-native-build.log"
        mkdir -p "$STATE_DIR" 2>/dev/null || true
        # Uma falha de compilação não pode ser silenciada: guarda o log, avisa o
        # usuário e NÃO avança o carimbo nativo para um commit que não compilou.
        if ! DOTFILES_DIR="$DOTFILES_DIR" bash "$DOTFILES_DIR/tools/build.sh" --only "$ONLY_ARG" --no-sudo >"$_native_build_log" 2>&1; then
            _native_build_failed=true
            log_event "native build FAILED for ${ONLY_ARG} (log: ${_native_build_log})"
        fi
    fi

    # Keep native-build.stamp aligned with HEAD only when the incremental native
    # update (or no-op update with no Rust changes) finished without failures.
    if [ "$_native_build_failed" = false ] && [ "$build_mode" != "binary" ] && [ -f "$STATE_DIR/native-build.stamp" ]; then
        local _st_cpu _st_rustc _cur_cpu _cur_rustc _new_head
        _st_cpu="$(grep -m1 '^CPU_ARCH=' "$STATE_DIR/native-build.stamp" 2>/dev/null | cut -d= -f2- || true)"
        _st_rustc="$(grep -m1 '^RUSTC=' "$STATE_DIR/native-build.stamp" 2>/dev/null | cut -d= -f2- || true)"
        _cur_cpu="$(grep -m1 '^CPU_ARCH=' "$CONFIG_DIR/soberano/system.conf" 2>/dev/null | cut -d= -f2- | tr -d '"' || true)"
        _cur_rustc="$(rustc --version 2>/dev/null || echo unknown)"
        _new_head="$(git -C "$DOTFILES_DIR" rev-parse HEAD 2>/dev/null || echo unknown)"
        if [ -n "$_st_cpu" ] && { [ -z "$_cur_cpu" ] || [ "$_st_cpu" = "$_cur_cpu" ]; } && [ "$_st_rustc" = "$_cur_rustc" ] && [ "$_new_head" != "unknown" ]; then
            printf 'COMMIT=%s\nCPU_ARCH=%s\nRUSTC=%s\n' "$_new_head" "$_st_cpu" "$_cur_rustc" \
                > "$STATE_DIR/native-build.stamp" 2>/dev/null || true
        fi
    fi

    # 2. Sync config symlinks, ~/.local/bin links, and systemd user units
    sync_symlinks_and_units

    # 3. Re-import Wayle SVG icons BEFORE restarting Wayle or applying a bar preset
    if printf '%s\n' "$CHANGED_FILES" | grep -qE "^config/wayle/" && command -v wayle >/dev/null 2>&1; then
        wayle icons setup >/dev/null 2>&1 || true
        [ -d "$DOTFILES_DIR/config/wayle/icons" ] && wayle icons import "$DOTFILES_DIR/config/wayle/icons" >/dev/null 2>&1 || true
        wayle icons sync >/dev/null 2>&1 || true
        mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}" 2>/dev/null || true
        touch "${XDG_CACHE_HOME:-$HOME/.cache}/soberano_wayle_icons.stamp" 2>/dev/null || true
    fi

    # 4. Sync installed GitHub Store themes & re-apply active theme/bar (native preset OR ext:<slug>)
    EXT_STATE="${XDG_CACHE_HOME:-$HOME/.cache}/soberano_active_ext_theme.txt"
    ACTIVE_EXT=""
    if [ -f "$EXT_STATE" ]; then
        ACTIVE_EXT=$(tr -d '[:space:]' < "$EXT_STATE" 2>/dev/null || true)
    fi
    EXT_THEME_TOML="${XDG_DATA_HOME:-$HOME/.local/share}/soberano/themes/$ACTIVE_EXT/theme.toml"
    HAS_ACTIVE_EXT=false
    if [ -n "$ACTIVE_EXT" ] && [ -f "$EXT_THEME_TOML" ]; then
        HAS_ACTIVE_EXT=true
    fi

    NEED_WAYLE_REAPPLY=false
    if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(config/wayle/config\.toml|config/wayle/styles/|scripts/WayleBarPresetSelect\.sh|scripts/soberano-theme-rs$|tools/soberano-theme-rs/|scripts/soberano-theme-hud-rs$|tools/soberano-theme-hud-rs/)"; then
        NEED_WAYLE_REAPPLY=true
    fi

    PRESET_STATE="${XDG_CACHE_HOME:-$HOME/.cache}/soberano_wayle_preset.txt"
    WAYLE_RELOADED=false
    if [ -x "$DOTFILES_DIR/scripts/soberano-theme-rs" ]; then
        if [ "$NEED_WAYLE_REAPPLY" = true ] && [ "$HAS_ACTIVE_EXT" = true ]; then
            "$DOTFILES_DIR/scripts/soberano-theme-rs" store upgrade --quiet --no-apply 2>/dev/null || true
        else
            "$DOTFILES_DIR/scripts/soberano-theme-rs" store upgrade --quiet 2>/dev/null || true
        fi
    fi

    if [ "$NEED_WAYLE_REAPPLY" = true ]; then
        if [ "$HAS_ACTIVE_EXT" = true ] && [ -x "$DOTFILES_DIR/scripts/soberano-theme-rs" ]; then
            "$DOTFILES_DIR/scripts/soberano-theme-rs" "ext:${ACTIVE_EXT}" >/dev/null 2>&1 || true
            WAYLE_RELOADED=true
        elif [ -f "$PRESET_STATE" ]; then
            SAVED_PRESET=$(tr -d '[:space:]' < "$PRESET_STATE" 2>/dev/null || true)
            if [[ "$SAVED_PRESET" =~ ^[0-9]+$ ]] && [ -x "$DOTFILES_DIR/scripts/WayleBarPresetSelect.sh" ]; then
                "$DOTFILES_DIR/scripts/WayleBarPresetSelect.sh" "$SAVED_PRESET" >/dev/null 2>&1 || true
                WAYLE_RELOADED=true
            fi
        fi
    fi

    if printf '%s\n' "$CHANGED_FILES" | grep -q "^config/matugen/" && command -v matugen >/dev/null 2>&1; then
        local cur_wp=""
        local wp_cache="${XDG_CACHE_HOME:-$HOME/.cache}/soberano_wallpaper.txt"
        [ -f "$wp_cache" ] && cur_wp=$(tr -d '\r\n' < "$wp_cache" 2>/dev/null || true)
        if [ -n "$cur_wp" ] && [ -f "$cur_wp" ]; then
            local mat_scheme="scheme-vibrant"
            local mat_mode="dark"
            local sc_cache="${XDG_CACHE_HOME:-$HOME/.cache}/soberano_matugen_scheme.txt"
            local lt_cache="${XDG_CACHE_HOME:-$HOME/.cache}/soberano_matugen_light.txt"
            [ -f "$sc_cache" ] && mat_scheme="scheme-$(tr -d '[:space:]' < "$sc_cache" 2>/dev/null | sed 's/^scheme-//')"
            [ -f "$lt_cache" ] && [ "$(tr -d '[:space:]' < "$lt_cache" 2>/dev/null || true)" = "true" ] && mat_mode="light"
            matugen image "$cur_wp" -t "$mat_scheme" -m "$mat_mode" >/dev/null 2>&1 || true
        fi
    fi

    # O daemon do overview segura o inode antigo depois de o binário ser
    # trocado no disco; derruba para o próximo Super + A abrir o build novo.
    if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(scripts/soberano-overview-rs|tools/soberano-overview-rs/)"; then
        pkill -f '^/.*soberano-overview-rs$' 2>/dev/null || true
    fi

    # Targeted reload of desktop services
    if printf '%s\n' "$CHANGED_FILES" | grep -q "^config/hypr/"; then
        if command -v hyprctl >/dev/null 2>&1 && [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
            hyprctl reload >/dev/null 2>&1 || true
            sleep 0.5
            check_hypr_config "$OLD_HEAD"
        fi
    fi

    # A carcaça Quickshell não tem mais config no repo; encerra se ainda roda.
    if printf '%s\n' "$CHANGED_FILES" | grep -q "^config/quickshell/"; then
        pkill -x qs 2>/dev/null || true
    fi

    if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(scripts/soberano-bar-rs$|tools/soberano-bar-rs/|config/systemd/user/soberano-bar\.service$)"; then
        if command -v systemctl >/dev/null 2>&1 && systemctl --user is-active --quiet soberano-bar.service 2>/dev/null; then
            systemctl --user restart soberano-bar.service >/dev/null 2>&1 || true
        fi
    elif [ "$WAYLE_RELOADED" = false ] && printf '%s\n' "$CHANGED_FILES" | grep -qE "^(config/wayle/|config/systemd/user/wayle\.service\.d/)"; then
        if [ -x "$DOTFILES_DIR/scripts/soberano-bar-rs" ] && "$DOTFILES_DIR/scripts/soberano-bar-rs" reload >/dev/null 2>&1; then
            :
        elif command -v systemctl >/dev/null 2>&1 && systemctl --user is-active --quiet soberano-bar.service 2>/dev/null; then
            systemctl --user restart soberano-bar.service >/dev/null 2>&1 || true
        elif command -v systemctl >/dev/null 2>&1 && systemctl --user is-active --quiet wayle.service 2>/dev/null; then
            systemctl --user restart wayle.service >/dev/null 2>&1 || true
        fi
    fi

    # Sound daemon (Rust native). Restart on code change, start when absent,
    # and clean up any lingering legacy Python daemon if present.
    # Note: "soberano-soundd-rs" is 18 chars (> Linux 15-char /proc/pid/comm limit),
    # so always match via anchored full-cmdline (-f), never -x.
    SOUND_DAEMON_RS="$DOTFILES_DIR/scripts/soberano-soundd-rs"
    SOUND_DAEMON_RE='(^|/)soberano-soundd-rs([[:space:]]|$)'
    SOUND_SOCK_GLOB="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"/hypr/*/.socket.sock
    if compgen -G "$SOUND_SOCK_GLOB" >/dev/null; then
        pkill -f "soberano-soundd\.py" 2>/dev/null || true
        if command -v systemctl >/dev/null 2>&1 && [ -f "$CONFIG_DIR/systemd/user/soberano-soundd.service" ]; then
            systemctl --user enable soberano-soundd.service >/dev/null 2>&1 || true
            # Migrate off any stray non-systemd setsid instance when code/sounds changed or unit wasn't active
            if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(scripts/soberano-sound|tools/soberano-soundd-rs/|sounds/|config/systemd/user/soberano-soundd\.service$)" \
                || ! systemctl --user is-active --quiet soberano-soundd.service 2>/dev/null; then
                if ! systemctl --user is-active --quiet soberano-soundd.service 2>/dev/null; then
                    pkill -f "$SOUND_DAEMON_RE" 2>/dev/null || true
                    sleep 0.2
                fi
                systemctl --user reset-failed soberano-soundd.service >/dev/null 2>&1 || true
                systemctl --user restart soberano-soundd.service >/dev/null 2>&1 || true
            fi
        else
            if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(scripts/soberano-sound|tools/soberano-soundd-rs/|sounds/)"; then
                pkill -f "$SOUND_DAEMON_RE" 2>/dev/null || true
                for _ in $(seq 1 20); do
                    pgrep -f "$SOUND_DAEMON_RE" >/dev/null 2>&1 || break
                    sleep 0.1
                done
                pkill -9 -f "$SOUND_DAEMON_RE" 2>/dev/null || true
            fi
            if ! pgrep -f "$SOUND_DAEMON_RE" >/dev/null 2>&1 && [ -x "$SOUND_DAEMON_RS" ]; then
                setsid -f "$SOUND_DAEMON_RS" >/dev/null 2>&1 || true
            fi
        fi
    fi

    # Native audio manager daemon (soberano-audiod): respect explicit user opt-out
    # (`systemctl --user disable/mask soberano-audiod.service` or ~/.config/soberano/audio/disabled).
    # Never re-enable a disabled/masked service on update; only restart when already enabled or
    # running and the binary/crate/unit changed, the running process maps an older inode, or the
    # enabled service died while PipeWire is up.
    if command -v systemctl >/dev/null 2>&1 && [ -f "$CONFIG_DIR/systemd/user/soberano-audiod.service" ]; then
        _audiod_enabled="$(systemctl --user is-enabled soberano-audiod.service 2>/dev/null || true)"
        _audiod_active=false
        systemctl --user is-active --quiet soberano-audiod.service 2>/dev/null && _audiod_active=true
        _audiod_optout=false
        if [ -f "$CONFIG_DIR/soberano/audio/disabled" ] \
            || [ "$_audiod_enabled" = "masked" ] \
            || [ "$_audiod_enabled" = "masked-runtime" ] \
            || { [ "$_audiod_enabled" = "disabled" ] && [ "$_audiod_active" = false ]; }; then
            _audiod_optout=true
        fi
        if [ "$_audiod_optout" = false ]; then
            _audiod_pw_up=false
            if systemctl --user is-active --quiet pipewire.service 2>/dev/null \
                || [ -S "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/pipewire-0" ] \
                || pgrep -u "$(id -u)" -x pipewire >/dev/null 2>&1; then
                _audiod_pw_up=true
            fi
            _audiod_restart=false
            if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(scripts/soberano-audiod(-rs)?$|tools/soberano-audiod-rs/|config/systemd/user/soberano-audiod\.service$)" \
                || [ "$_audiod_active" = false ]; then
                _audiod_restart=true
            elif [ -x "$DOTFILES_DIR/scripts/soberano-audiod" ]; then
                _audiod_pid="$(systemctl --user show -p MainPID --value soberano-audiod.service 2>/dev/null | tr -d '[:space:]' || true)"
                if [ -n "$_audiod_pid" ] && [ "$_audiod_pid" != "0" ]; then
                    _audiod_proc_key="$(stat -Lc '%d:%i' "/proc/$_audiod_pid/exe" 2>/dev/null || true)"
                    _audiod_bin_key="$(stat -Lc '%d:%i' "$DOTFILES_DIR/scripts/soberano-audiod" 2>/dev/null || true)"
                    if [ -n "$_audiod_bin_key" ] && [ "$_audiod_proc_key" != "$_audiod_bin_key" ]; then
                        _audiod_restart=true
                    fi
                else
                    _audiod_restart=true
                fi
            fi
            if [ "$_audiod_restart" = true ] && [ "$_audiod_pw_up" = true ]; then
                systemctl --user reset-failed soberano-audiod.service >/dev/null 2>&1 || true
                systemctl --user restart soberano-audiod.service >/dev/null 2>&1 || true
            fi
        fi
    fi

    # Native Polkit authentication agent (soberano-polkit): retire hyprpolkitagent cleanly
    if command -v systemctl >/dev/null 2>&1 && [ -f "$CONFIG_DIR/systemd/user/soberano-polkit.service" ]; then
        systemctl --user disable --now hyprpolkitagent.service >/dev/null 2>&1 || true
        pkill -f '[/]usr/lib/hyprpolkitagent/hyprpolkitagent' >/dev/null 2>&1 || true
        systemctl --user enable soberano-polkit.service >/dev/null 2>&1 || true
        if [ -n "${WAYLAND_DISPLAY:-}${HYPRLAND_INSTANCE_SIGNATURE:-}" ]; then
            if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(scripts/soberano-polkit(d|-rs)$|tools/soberano-polkit-rs/|config/systemd/user/soberano-polkit\.service$)" \
                || ! systemctl --user is-active --quiet soberano-polkit.service 2>/dev/null; then
                sleep 0.1
                systemctl --user reset-failed soberano-polkit.service >/dev/null 2>&1 || true
                systemctl --user restart soberano-polkit.service >/dev/null 2>&1 || true
            fi
        fi
    fi

    if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(tools/soberano-cockpit-bar-rs/|scripts/soberano-cockpit-bar-rs$)"; then
        if command -v systemctl >/dev/null 2>&1 && systemctl --user is-active --quiet soberano-cockpit-bar 2>/dev/null; then
            systemctl --user stop soberano-cockpit-bar 2>/dev/null || true
            systemctl --user reset-failed soberano-cockpit-bar 2>/dev/null || true
            systemd-run --user --collect --setenv=__GLX_VENDOR_LIBRARY_NAME= --setenv=GDK_BACKEND=wayland --setenv=GSK_RENDERER=cairo --setenv=GDK_DISABLE=vulkan,gl,dmabuf --unit=soberano-cockpit-bar "$HOME/.local/bin/soberano-cockpit-bar-rs" >/dev/null 2>&1 || true
        fi
    fi

    if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(tools/soberano-draft-ruler-rs/|scripts/soberano-draft-ruler-rs$)"; then
        if command -v systemctl >/dev/null 2>&1 && systemctl --user is-active --quiet soberano-draft-ruler 2>/dev/null; then
            systemctl --user stop soberano-draft-ruler 2>/dev/null || true
            systemctl --user reset-failed soberano-draft-ruler 2>/dev/null || true
            systemd-run --user --collect --setenv=__GLX_VENDOR_LIBRARY_NAME= --setenv=GDK_BACKEND=wayland --setenv=GSK_RENDERER=cairo --setenv=GDK_DISABLE=vulkan,gl,dmabuf --unit=soberano-draft-ruler "$DOTFILES_DIR/scripts/soberano-draft-ruler-rs" >/dev/null 2>&1 || true
        fi
    fi

    if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(tools/soberano-cursors-gen-rs/|scripts/soberano-cursors-gen-rs$)" && [ -x "$DOTFILES_DIR/scripts/soberano-cursors-gen-rs" ]; then
        "$DOTFILES_DIR/scripts/soberano-cursors-gen-rs" --all --force --restore --quiet >/dev/null 2>&1 || true
    fi

    # Live wallpaper/watcher/shim atualizados: reaplica o live ativo com os novos
    # binários (o engine roda com --no-fullscreen-pause e o watcher assume a pausa).
    if printf '%s\n' "$CHANGED_FILES" | grep -qE "^(scripts/(wallpaper-picker-rs|soberano-wallpaper-watcher-rs|libsoberano_lwe_mouse\.so)$|tools/(wallpaper-picker-rs|soberano-wallpaper-watcher-rs)/(src/|Cargo\.(toml|lock)$)|tools/soberano-lwe-mouse-shim/)"; then
        reload_active_livewallpaper_after_update
    fi

    run_migrations
    offer_legacy_retirement
    ensure_greeter_login
    ensure_system_dependencies
    ensure_root_helpers
    check_power_helper_notice
    check_sysup_helper_notice
    check_bigpicture_session_notice
    check_system_updates_notice
    record_last_good_rev || true
    # Backup durável já cumpriu seu papel (restauração + pop do stash concluídos).
    # Limpa o backup ANTES do marcador: se cair entre os dois, o --resume apenas
    # reexecuta um post_pull idempotente sem reaplicar snapshot antigo.
    rm -rf "$BACKUP_DIR" 2>/dev/null || true
    rm -f "$PENDING_MARKER"

    NEW_REV=$(git rev-parse --short HEAD 2>/dev/null || echo "revisão recente")
    log_event "post_pull complete (${NEW_REV})"
    if [ "$STASH_CONFLICT" = true ]; then
        local where=""
        [ -n "${EDIT_BACKUP_DIR:-}" ] && where=" Cópia das edições: ${EDIT_BACKUP_DIR}."
        notify "Atualizado com Aviso ($NEW_REV)" "Sistema atualizado; suas edições manuais em arquivos rastreados foram salvas no git stash.${where} Use config/hypr/config/user_binds.lua para o futuro." "normal"
    elif [ "${_native_build_failed:-false}" = true ]; then
        notify "Atualizado com Aviso ($NEW_REV)" "Sistema atualizado, mas a compilação nativa falhou; os binários portáteis foram mantidos e o carimbo nativo não avançou. Log: ${STATE_DIR}/last-native-build.log" "normal"
    else
        notify "Soberano Atualizado" "Upgrade concluído para (${NEW_REV})!" "normal"
    fi
}

OLD_HEAD=$(git rev-parse HEAD)

# Re-execução: um pull já trouxe o updater novo e o trabalho de rede terminou.
if [ "$RESUME" = true ]; then
    OLD_HEAD="${RESUME_FROM:-$OLD_HEAD}"
    NEW_HEAD=$(git rev-parse HEAD)
    CHANGED_FILES=$(git diff --name-only "$OLD_HEAD" "$NEW_HEAD" 2>/dev/null || true)
    STASH_CONFLICT="$RESUME_CONFLICT"
    [ -n "${EDIT_BACKUP_DIR:-}" ] || EDIT_BACKUP_DIR=$(cat "$STATE_DIR/last-edit-backup" 2>/dev/null || true)
    post_pull
    exit 0
fi

printf '%s\n' "$OLD_HEAD" > "$PENDING_MARKER" 2>/dev/null || true
log_event "pulling origin/${BRANCH} from ${OLD_HEAD}"

if git -c gc.auto=0 pull --rebase origin "$BRANCH" --quiet 2>/dev/null; then
    NEW_HEAD=$(git rev-parse HEAD)
    CHANGED_FILES=$(git diff --name-only "$OLD_HEAD" "$NEW_HEAD" 2>/dev/null || true)
    log_event "pulled ${OLD_HEAD} -> ${NEW_HEAD}"

    restore_runtime_backups "$CHANGED_FILES"

    # Safely pop non-runtime user changes; never leave conflict markers in live configs
    if [ "$STASHED" = true ]; then
        if ! git stash pop --quiet 2>/dev/null; then
            STASH_CONFLICT=true
            git reset --hard HEAD --quiet 2>/dev/null || true
            restore_runtime_backups "$CHANGED_FILES"
        fi
    fi

    reexec_if_updater_changed "$OLD_HEAD" "$NEW_HEAD"
    post_pull
else
    rm -f "$PENDING_MARKER"
    git rebase --abort 2>/dev/null || true
    restore_runtime_backups ""
    if [ "$STASHED" = true ]; then
        git stash pop --quiet 2>/dev/null || true
    fi
    runtime_backup_meta_del STASH_HASH
    rm -rf "$BACKUP_DIR" 2>/dev/null || true
    log_event "rebase failed on origin/${BRANCH}"
    notify "Falha na Sincronização" "Não foi possível aplicar o rebase automático em $DOTFILES_DIR. Verifique git status." "critical"
    exit 1
fi
