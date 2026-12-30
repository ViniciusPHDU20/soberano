#!/usr/bin/env bash
# 0013 — expõe o gerenciador opt-in soberano-eac-feature (default disabled, zero sudo)
# 100% silenciosa e idempotente: nunca ativa o EAC Sandbox sozinha nem polui o menu;
# apenas garante o symlink soberano-eac-feature e reconcilia caso já esteja habilitado.
set -uo pipefail

DOTFILES_DIR="${DOTFILES_DIR:-$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)}"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"

[ -f "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" ] || exit 0

chmod +x "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" 2>/dev/null || true
[ -f "$DOTFILES_DIR/scripts/soberano-eac-sandbox" ] \
    && chmod +x "$DOTFILES_DIR/scripts/soberano-eac-sandbox" 2>/dev/null || true
[ -f "$DOTFILES_DIR/scripts/soberano-eac-helper" ] \
    && chmod +x "$DOTFILES_DIR/scripts/soberano-eac-helper" 2>/dev/null || true

mkdir -p "$BIN_DIR" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" "$BIN_DIR/soberano-eac-feature" 2>/dev/null || true

# Reconcilia links/atalho somente se o usuário já configurou explicitamente enabled
if bash "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" is-enabled 2>/dev/null; then
    bash "$DOTFILES_DIR/scripts/soberano-eac-feature.sh" apply 2>/dev/null || true
fi

exit 0
