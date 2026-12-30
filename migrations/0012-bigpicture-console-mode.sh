#!/usr/bin/env bash
# 0012 — integração segura do Soberano Big Picture (links, .desktop de app)
# 100% silenciosa, idempotente e sem sudo: entrega o launcher 10-foot e o script
# da sessão dedicada ao usuário existente sem tocar em /etc ou quebrar o desktop.
set -uo pipefail

DOTFILES_DIR="${DOTFILES_DIR:-$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)}"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"

[ -f "$DOTFILES_DIR/scripts/soberano-bigpicture-rs" ] || exit 0

chmod +x "$DOTFILES_DIR/scripts/soberano-bigpicture-rs" 2>/dev/null || true
[ -f "$DOTFILES_DIR/scripts/soberano-bigpicture-session" ] \
    && chmod +x "$DOTFILES_DIR/scripts/soberano-bigpicture-session" 2>/dev/null || true

mkdir -p "$BIN_DIR" "$APP_DIR" 2>/dev/null || true

ln -sfn "$DOTFILES_DIR/scripts/soberano-bigpicture-rs" "$BIN_DIR/soberano-bigpicture-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-bigpicture-rs" "$BIN_DIR/soberano-bigpicture" 2>/dev/null || true
if [ -x "$DOTFILES_DIR/scripts/soberano-bigpicture-session" ]; then
    ln -sfn "$DOTFILES_DIR/scripts/soberano-bigpicture-session" "$BIN_DIR/soberano-bigpicture-session" 2>/dev/null || true
fi

cat > "$APP_DIR/soberano-bigpicture.desktop" << DESKTOP_EOF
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

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

exit 0
