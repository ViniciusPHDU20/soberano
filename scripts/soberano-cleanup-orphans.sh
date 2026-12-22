#!/usr/bin/env bash
# ==============================================================================
# Soberano — Limpeza Segura de Pacotes Órfãos (Arch Linux / CachyOS)
# Usa estritamente `pacman -Qdtq` (dependências não exigidas nem obrigatória
# nem opcionalmente por nenhum pacote instalado — preserva todos os optdepends).
#
# Uso:
#   soberano-cleanup-orphans.sh [--list] [--yes|-y] [--dry-run]
# ==============================================================================
set -euo pipefail

LIST_ONLY=false
AUTO_YES=false
DRY_RUN=false

while [ $# -gt 0 ]; do
    case "$1" in
        --list)    LIST_ONLY=true ;;
        --yes|-y)  AUTO_YES=true ;;
        --dry-run) DRY_RUN=true ;;
        -h|--help)
            cat <<'EOF'
soberano-cleanup-orphans — Limpeza segura de pacotes órfãos do Arch (pacman -Qdtq)
Uso:
  soberano-cleanup-orphans [--list] [--yes|-y] [--dry-run]

Flags:
  --list     Imprime 1 pacote órfão estrito por linha (sem sudo) e sai
  --yes      Remove sem prompt interativo (com pacman -Rns em até 5 passadas)
  --dry-run  Mostra o comando que seria executado sem alterar pacotes
EOF
            exit 0
            ;;
        *)
            echo "Opção desconhecida: $1" >&2
            exit 2
            ;;
    esac
    shift
done

command -v pacman >/dev/null 2>&1 || exit 0

list_strict_orphans() {
    # -d = instalado como dependência; -t = não exigido nem como optdepend de nada
    LC_ALL=C pacman -Qdtq 2>/dev/null | grep -E '^[a-z0-9@._+][a-z0-9@._+-]*$' || true
}

mapfile -t ORPHANS < <(list_strict_orphans)

if [ "$LIST_ONLY" = true ]; then
    [ ${#ORPHANS[@]} -gt 0 ] && printf '%s\n' "${ORPHANS[@]}"
    exit 0
fi

if [ ${#ORPHANS[@]} -eq 0 ]; then
    printf '\033[1;32m✓\033[0m Nenhum pacote órfão estrito encontrado (pacman -Qdtq vazio).\n'
    exit 0
fi

if [ "$DRY_RUN" = true ]; then
    printf '[dry-run] sudo pacman -Rns --noconfirm -- %s\n' "${ORPHANS[*]}"
    exit 0
fi

if [ -e /var/lib/pacman/db.lck ]; then
    printf '\033[1;33m⚠\033[0m Banco do pacman ocupado (/var/lib/pacman/db.lck); limpeza de órfãos adiada.\n' >&2
    exit 1
fi

printf '\n\033[1;36m::\033[0m \033[1mPacotes órfãos detectados (%d) — optdepends preservados (pacman -Qdtq):\033[0m\n' "${#ORPHANS[@]}"
for p in "${ORPHANS[@]}"; do
    _ver="$(LC_ALL=C pacman -Q "$p" 2>/dev/null | awk '{print $2}' || true)"
    printf '   • %s %s\n' "$p" "${_ver:+($_ver)}"
done
printf '\n'

if [ "$AUTO_YES" != true ]; then
    if [ ! -t 0 ] && [ "${SOBERANO_CLEANUP_FORCE_TTY:-0}" != "1" ]; then
        printf ':: Sessão não interativa; passe --yes para remover automaticamente.\n'
        exit 0
    fi
    printf 'Remover estes %d pacote(s) órfão(s) com pacman -Rns? [s/N] ' "${#ORPHANS[@]}"
    read -r reply || reply=""
    case "${reply,,}" in
        s|sim|y|yes) ;;
        *)
            printf ':: Órfãos mantidos.\n'
            exit 0
            ;;
    esac
fi

TOTAL_REMOVED=()
for _pass in 1 2 3 4 5; do
    mapfile -t CUR < <(list_strict_orphans)
    [ ${#CUR[@]} -eq 0 ] && break
    if ! sudo pacman -Rns --noconfirm -- "${CUR[@]}"; then
        printf '\033[1;33m⚠\033[0m Falha ao remover lote de órfãos na passada %d; mantendo estado consistente.\n' "$_pass" >&2
        break
    fi
    _pass_removed=0
    for _p in "${CUR[@]}"; do
        if ! pacman -Qq -- "$_p" >/dev/null 2>&1; then
            TOTAL_REMOVED+=("$_p")
            _pass_removed=$((_pass_removed + 1))
        fi
    done
    [ "$_pass_removed" -eq 0 ] && break
done

if [ ${#TOTAL_REMOVED[@]} -gt 0 ]; then
    printf '\033[1;32m✓\033[0m %d pacote(s) órfão(s) removido(s) com segurança: %s\n' "${#TOTAL_REMOVED[@]}" "${TOTAL_REMOVED[*]}"
else
    printf ':: Nenhum pacote órfão foi removido.\n'
fi
