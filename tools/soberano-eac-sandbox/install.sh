#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
BUILD_USER="${SUDO_USER:-$(id -un)}"
BIN_GUI="${ROOT_DIR}/target/release/soberano-eac-sandbox"
BIN_HELPER="${ROOT_DIR}/target/release/soberano-eac-helper"

echo ":: Compilando soberano-eac-sandbox e soberano-eac-helper (x86-64 portátil, 0 AVX-512)..."
build_cmd="cd '${ROOT_DIR}' && RUSTFLAGS='-C target-cpu=x86-64' cargo build --release"
if [ "$(id -u)" -eq 0 ] && [ "${BUILD_USER}" != "root" ]; then
    su - "${BUILD_USER}" -c "${build_cmd}"
else
    bash -c "${build_cmd}"
fi

if command -v objdump >/dev/null 2>&1; then
    for bin in "${BIN_GUI}" "${BIN_HELPER}"; do
        zmm="$(objdump -d "${bin}" | grep -c '%zmm' || true)"
        if [ "${zmm}" -ne 0 ]; then
            echo "✗ ERRO: ${bin} contém ${zmm} instruções AVX-512 (%zmm)!" >&2
            exit 1
        fi
    done
    echo "✓ Portabilidade validada: 0 instruções AVX-512 (%zmm) em ambos os binários."
fi

install_files() {
    install -Dm755 "${BIN_GUI}" /usr/local/bin/soberano-eac-sandbox
    install -Dm755 "${BIN_HELPER}" /usr/local/lib/soberano-eac-sandbox/soberano-eac-helper
    install -Dm644 "${ROOT_DIR}/polkit/org.soberano.eac-sandbox.policy" /usr/share/polkit-1/actions/org.soberano.eac-sandbox.policy
    install -Dm644 "${ROOT_DIR}/desktop/soberano-eac-sandbox.desktop" /usr/local/share/applications/soberano-eac-sandbox.desktop
    install -Dm644 "${ROOT_DIR}/assets/soberano-eac-sandbox.svg" /usr/local/share/icons/hicolor/scalable/apps/soberano-eac-sandbox.svg
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database /usr/local/share/applications >/dev/null 2>&1 || true
    fi
}

echo ":: Instalando binários, política Polkit e atalho de menu..."
if [ "$(id -u)" -eq 0 ]; then
    install_files
else
    sudo bash -c "$(declare -f install_files); ROOT_DIR='${ROOT_DIR}'; BIN_GUI='${BIN_GUI}'; BIN_HELPER='${BIN_HELPER}'; install_files"
fi

echo "✓ Soberano EAC Sandbox instalado com sucesso!"
echo "  - Interface gráfica : soberano-eac-sandbox"
echo "  - Diagnóstico CLI   : soberano-eac-sandbox --check"
echo "  - Helper Polkit     : /usr/local/lib/soberano-eac-sandbox/soberano-eac-helper"
