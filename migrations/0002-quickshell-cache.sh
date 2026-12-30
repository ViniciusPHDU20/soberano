#!/usr/bin/env bash
# 0002 — cache QML do Quickshell
# QML compilado e shaders ficam em ~/.cache/quickshell. Nada mais lê esse
# diretório; é lixo puro depois da aposentadoria.
set -uo pipefail

BASE_CACHE="${CACHE_DIR:-${XDG_CACHE_HOME:-${HOME:-}/.cache}}"
if [ -z "$BASE_CACHE" ] || [ "${BASE_CACHE#/}" = "$BASE_CACHE" ]; then
    printf 'aviso: diretório de cache inválido, ignorando limpeza\n' >&2
    exit 0
fi

CANON_BASE="$(realpath -m "$BASE_CACHE" 2>/dev/null || true)"
CANON_HOME="$(realpath -m "${HOME:-/nonexistent}" 2>/dev/null || true)"
if [ -z "$CANON_BASE" ] || [ "$CANON_BASE" = "/" ] || [ "$CANON_BASE" = "$CANON_HOME" ]; then
    printf 'aviso: recusando limpar caminho de cache inseguro (%s)\n' "${CANON_BASE:-vazio}" >&2
    exit 0
fi

TARGET="$CANON_BASE/quickshell"
if [ -L "$TARGET" ]; then
    printf 'aviso: %s é symlink — recusando remover recursivamente\n' "$TARGET" >&2
    exit 0
fi
if [ -d "$TARGET" ]; then
    if ! rm -rf -- "$TARGET"; then
        printf 'aviso: falha ao remover cache antigo em %s\n' "$TARGET" >&2
        exit 1
    fi
fi
printf 'cache do quickshell limpo\n'
exit 0
