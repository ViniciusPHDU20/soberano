#!/usr/bin/env bash
# 0011 — consolidação do Soberano Files (links, .desktop, MIME inode/directory)
# 100% silenciosa, idempotente e sem sudo: garante que o gerenciador nativo
# soberano-files-rs seja o padrão de pastas antes que soberano-cleanup-legacy
# aposente o pacote legado `nemo` (e seus órfãos via pacman -Qdtq).
set -uo pipefail

DOTFILES_DIR="${DOTFILES_DIR:-$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)}"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"

[ -x "$DOTFILES_DIR/scripts/soberano-files-rs" ] || exit 0

mkdir -p "$BIN_DIR" "$APP_DIR" 2>/dev/null || true

ln -sfn "$DOTFILES_DIR/scripts/soberano-files-rs" "$BIN_DIR/soberano-files-rs" 2>/dev/null || true
ln -sfn "$DOTFILES_DIR/scripts/soberano-files-rs" "$BIN_DIR/soberano-files" 2>/dev/null || true

cat > "$APP_DIR/soberano-files.desktop" << DESKTOP_EOF
[Desktop Entry]
Type=Application
Name=Soberano Files
GenericName=Gerenciador de Arquivos
Comment=Gerenciador de arquivos nativo em Rust + GTK4 com Cofre Soberano (.svault) e compactação AES-256
Exec=${DOTFILES_DIR}/scripts/soberano-files-rs %U
Icon=system-file-manager
Terminal=false
Categories=System;FileTools;FileManager;
MimeType=inode/directory;
Keywords=arquivos;pastas;files;explorer;cofre;svault;soberano;
DESKTOP_EOF

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

if command -v xdg-mime >/dev/null 2>&1; then
    _cur_fm="$(xdg-mime query default inode/directory 2>/dev/null || true)"
    if [ -z "$_cur_fm" ] || [ "$_cur_fm" = "kitty-open.desktop" ] || [ "$_cur_fm" = "nemo.desktop" ]; then
        xdg-mime default soberano-files.desktop inode/directory >/dev/null 2>&1 || true
    fi
fi

exit 0
