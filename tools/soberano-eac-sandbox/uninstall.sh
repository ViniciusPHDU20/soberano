#!/usr/bin/env bash
set -euo pipefail

echo ":: Removendo binários e integrações do Soberano EAC Sandbox (a sandbox do usuário e os jogos NÃO são apagados)..."
remove_files() {
    rm -f /usr/local/bin/soberano-eac-sandbox
    rm -f /usr/local/lib/soberano-eac-sandbox/soberano-eac-helper
    rmdir /usr/local/lib/soberano-eac-sandbox 2>/dev/null || true
    rm -f /usr/share/polkit-1/actions/org.soberano.eac-sandbox.policy
    rm -f /usr/local/share/applications/soberano-eac-sandbox.desktop
    rm -f /usr/local/share/icons/hicolor/scalable/apps/soberano-eac-sandbox.svg
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database /usr/local/share/applications >/dev/null 2>&1 || true
    fi
}

if [ "$(id -u)" -eq 0 ]; then
    remove_files
else
    sudo bash -c "$(declare -f remove_files); remove_files"
fi

echo "✓ Soberano EAC Sandbox desinstalado."
echo "  (Se quiser reverter a conta isolada antes de desinstalar, use a aba 2 -> Rollback.)"
