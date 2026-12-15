#!/usr/bin/env bash
# 0007 — regenerar todos os 48 pacotes de cursor (Onda 2 refeita + Wave 1 + built-ins)
# e garantir aplicação imediata em runtime ao atualizar para a v2.1.6+.
set -uo pipefail

DOTFILES_DIR="${DOTFILES_DIR:-$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)}"
GEN="$DOTFILES_DIR/scripts/soberano-cursors-gen-rs"

if [ -x "$GEN" ]; then
    "$GEN" --all --force --restore --quiet >/dev/null 2>&1 || true
fi

exit 0
