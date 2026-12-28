#!/usr/bin/env bash
# ==============================================================================
# Soberano — Store Dashboard Gallery QA (Headless Disposable Arch VM)
#
# Boots a disposable KVM overlay of base-arch.qcow2, runs the real clean
# install, starts greetd -> Hyprland, serves the local Soberano Themes catalog
# over HTTP, installs each of the 25 Store themes via the Store CLI
# (SHA-256 validated), opens the GTK4 dashboard, verifies the active dashboard
# profile + live bar edge, and captures an ordered 1920x1080 screenshot.
#
# Usage:
#   tools/qa-dashboard-gallery.sh [--repo PATH] [--store PATH] [--base-qcow PATH]
#                                 [--port 2225] [--shots DIR] [--keep-vm]
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
STORE_DIR="${HOME}/WORKSPACE_CORE/2_Projetos_e_Bots/soberano-themes"
BASE_QCOW="${HOME}/VMs/soberano-test/base-arch.qcow2"
SSH_PORT="2225"
SHOTS_DIR="/tmp/soberano-qa/store-dashboard-shots"
KEEP_VM=false

while [ $# -gt 0 ]; do
    case "$1" in
        --repo)      REPO_DIR="$(readlink -f "$2")"; shift 2 ;;
        --store)     STORE_DIR="$(readlink -f "$2")"; shift 2 ;;
        --base-qcow) BASE_QCOW="$2"; shift 2 ;;
        --port)      SSH_PORT="$2"; shift 2 ;;
        --shots)     SHOTS_DIR="$(readlink -f "$2")"; shift 2 ;;
        --keep-vm)   KEEP_VM=true; shift ;;
        -h|--help)   sed -n '2,15p' "$0"; exit 0 ;;
        *) echo "Opção desconhecida: $1" >&2; exit 2 ;;
    esac
done

C_G=$'\033[1;32m'; C_R=$'\033[1;31m'; C_Y=$'\033[1;33m'; C_C=$'\033[1;36m'; C_0=$'\033[0m'
pass() { printf "${C_G}✓ PASS${C_0} %s\n" "$1"; }
fail() { printf "${C_R}✗ FAIL${C_0} %s\n" "$1" >&2; }
step() { printf "\n${C_C}=== %s ===${C_0}\n" "$1"; }

THEMES=(
    acrylic-studio-clean
    aero-cockpit
    obsidian-pillars
    kyoto-mirror
    solaris-frame
    neon-gridline
    yamanote-shinjuku
    ruled-looseleaf
    teenage-field
    eink-broadsheet
    celadon-porcelain
    alpine-sunlit
    city17-combine
    aperture-overgrown
    black-mesa-hev
    counter-strike-tactical
    dota-ancients
    mannco-tf2
    cassette-80s
    cyanotype-cad-pro
    amber-vfd-rack
    copper-astrolabe
    phosphor-matrix
    terracotta-clay
    arctic-sonar
    seraphim-ophanim
)

step "Galeria de Dashboards — 26 temas da Loja em VM Arch headless descartável"

for req in qemu-system-x86_64 qemu-img sshpass; do
    if ! command -v "$req" >/dev/null 2>&1; then
        fail "Dependência ausente no host: $req"
        exit 1
    fi
done
[ -f "$BASE_QCOW" ] || { fail "Imagem base ausente: $BASE_QCOW"; exit 1; }
[ -f "$STORE_DIR/registry.json" ] || { fail "Catálogo ausente em $STORE_DIR"; exit 1; }
[ -x "$REPO_DIR/scripts/soberano-dashboard-rs" ] || { fail "Binário do dashboard ausente em $REPO_DIR/scripts"; exit 1; }

if [ -f "$REPO_DIR/scripts/soberano-dashboard-rs" ]; then
    if objdump -d "$REPO_DIR/scripts/soberano-dashboard-rs" 2>/dev/null | grep -q '%zmm'; then
        fail "scripts/soberano-dashboard-rs contém %zmm (recompile com tools/build.sh --only soberano-dashboard-rs --portable)"
        exit 1
    fi
fi

QA_TMP_BASE="${SOBERANO_QA_TMPDIR:-/var/tmp}"
[ -d "$QA_TMP_BASE" ] && [ -w "$QA_TMP_BASE" ] || QA_TMP_BASE="/tmp"
TMP_VM="$(mktemp -d "${QA_TMP_BASE}/soberano-gallery-vm.XXXXXX")"
cleanup() {
    if [ "$KEEP_VM" = false ]; then
        if [ -f "$TMP_VM/qemu.pid" ]; then
            kill "$(cat "$TMP_VM/qemu.pid")" 2>/dev/null || true
            sleep 0.5
        fi
        rm -rf "$TMP_VM"
    else
        printf "${C_Y}! VM mantida em %s (porta %s)${C_0}\n" "$TMP_VM" "$SSH_PORT"
    fi
}
trap cleanup EXIT

cp /usr/share/edk2/x64/OVMF_VARS.4m.fd "$TMP_VM/ovmf-vars.fd"
qemu-img create -q -f qcow2 -F qcow2 -b "$BASE_QCOW" "$TMP_VM/disk.qcow2"

start_qa_vm() {
    rm -f "$TMP_VM/qemu.pid"
    setsid qemu-system-x86_64 \
        -name "Soberano-Gallery-VM" \
        -machine q35,accel=kvm \
        -enable-kvm \
        -cpu host \
        -smp 6 \
        -m 4G \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/x64/OVMF_CODE.4m.fd \
        -drive if=pflash,format=raw,file="$TMP_VM/ovmf-vars.fd" \
        -drive if=virtio,format=qcow2,file="$TMP_VM/disk.qcow2" \
        -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:${SSH_PORT}-:22" \
        -device virtio-net-pci,netdev=net0 \
        -device qemu-xhci -device usb-tablet \
        -device virtio-vga,xres=1920,yres=1080 -display none \
        -pidfile "$TMP_VM/qemu.pid" \
        >"$TMP_VM/qemu.log" 2>&1 </dev/null &
}

vm_ssh() {
    sshpass -p soberano ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5 -p "$SSH_PORT" soberano@localhost "$@"
}
vm_bash() {
    printf '%s\n' "$1" | vm_ssh 'bash -s'
}
wait_qa_ssh() {
    local tries="${1:-45}"
    for _ in $(seq 1 "$tries"); do
        if vm_ssh "true" 2>/dev/null; then
            return 0
        fi
        sleep 1
    done
    return 1
}

start_qa_vm
if ! wait_qa_ssh 45; then
    fail "Timeout aguardando SSH na VM descartável (porta $SSH_PORT)"
    cat "$TMP_VM/qemu.log" >&2
    exit 1
fi
pass "VM base pronta via SSH na porta $SSH_PORT"

# Stage the Store catalog with local HTTP URLs (packages + previews + registry)
DIST_DIR="$TMP_VM/store-dist"
mkdir -p "$DIST_DIR"
cp -a "$STORE_DIR/packages" "$STORE_DIR/previews" "$STORE_DIR/registry.json" "$DIST_DIR/"
sed -i "s#https://raw.githubusercontent.com/ViniciusPHDU20/soberano-themes/main#http://127.0.0.1:18765#g" "$DIST_DIR/registry.json"
tar -C "$DIST_DIR" -cf - . | vm_ssh "bash -c 'rm -rf /tmp/qa-gallery-dist && mkdir -p /tmp/qa-gallery-dist && tar -xf - -C /tmp/qa-gallery-dist'"
pass "Catálogo local da Loja (25 pacotes + previews + registry) enviado para a VM"

# Stage clean release snapshot (HEAD + modified/untracked tracked files, never host-local runtime files)
STAGE_DIR="$TMP_VM/dotfiles-stage"
mkdir -p "$STAGE_DIR"
git -C "$REPO_DIR" archive HEAD | tar -x -C "$STAGE_DIR"
while IFS= read -r -d '' entry; do
    rel="${entry:3}"
    case "$rel" in
        config/hypr/config/monitors.lua|config/fish/fish_variables|config/hypr/config/hardware.lua|config/btop/themes/matugen.theme|config/fuzzel/colors.ini|config/fuzzel/fuzzel.ini|config/hypr/config/animations.lua|config/hypr/config/colors_dynamic.lua|config/hypr/config/gaps_dynamic.lua|config/kitty/kitty.conf|config/kitty/themes/matugen.conf|config/wayle/config.toml|config/wayle/styles/index.scss|config/wayle/styles/_theme_font.scss) continue ;;
    esac
    if [ -f "$REPO_DIR/$rel" ]; then
        mkdir -p "$STAGE_DIR/$(dirname "$rel")"
        cp -a "$REPO_DIR/$rel" "$STAGE_DIR/$rel"
    elif [ ! -e "$REPO_DIR/$rel" ]; then
        rm -f "$STAGE_DIR/$rel"
    fi
done < <(git -C "$REPO_DIR" status --porcelain -uall -z)
tar -C "$STAGE_DIR" -cf - . | vm_ssh "bash -c 'rm -rf ~/dotfiles && mkdir -p ~/dotfiles && tar -xf - -C ~/dotfiles && cd ~/dotfiles && git init -q'"

t0=$(date +%s)
if vm_ssh "bash -lc 'cd ~/dotfiles && TERM=xterm-kitty ./install.sh --auto'" >"$TMP_VM/install.log" 2>&1; then
    pass "Instalação limpa Arch concluída em $(( $(date +%s) - t0 ))s"
else
    fail "Instalação limpa falhou! Últimas 40 linhas de $TMP_VM/install.log:"
    tail -n 40 "$TMP_VM/install.log" >&2
    exit 1
fi

# Boot the real graphical session (greetd -> start-hyprland -> autostart.lua)
if vm_bash '
sudo tee -a /etc/greetd/config.toml >/dev/null << EOF

[initial_session]
command = "start-hyprland"
user = "soberano"
EOF
sudo systemctl start greetd.service
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
for _ in $(seq 1 60); do
    sig=$(ls -1t "$XDG_RUNTIME_DIR/hypr" 2>/dev/null | head -n1 || true)
    wdisp=$(ls -1 "$XDG_RUNTIME_DIR"/wayland-* 2>/dev/null | grep -v "\.lock$" | head -n1 | xargs -r basename || true)
    if [ -n "$sig" ] && [ -n "$wdisp" ]; then
        export HYPRLAND_INSTANCE_SIGNATURE="$sig" WAYLAND_DISPLAY="$wdisp"
        if hyprctl layers 2>/dev/null | grep -q "soberano-bar-"; then
            exit 0
        fi
    fi
    sleep 0.5
done
echo "GREETD_HYPRLAND_BOOT_FAILED" >&2
systemctl status greetd.service --no-pager >&2 || true
exit 1
'; then
    pass "Sessão gráfica real greetd -> start-hyprland com Soberano Bar ativa"
else
    fail "Falha ao subir sessão gráfica na VM"
    exit 1
fi

step "Instalando os 25 temas da Loja, validando perfil ativo e capturando dashboards"

GALLERY_OK=0
if vm_ssh "env THEMES='${THEMES[*]}' bash -s" >"$TMP_VM/gallery.log" 2>&1 <<'REMOTE_SH'
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -1t "$XDG_RUNTIME_DIR/hypr" | head -n1)
export WAYLAND_DISPLAY=$(ls -1 "$XDG_RUNTIME_DIR"/wayland-* | grep -v "\.lock$" | head -n1 | xargs -r basename)
mkdir -p /tmp/qa-gallery/shots
rm -f /tmp/qa-gallery/shots/*.png

python3 -m http.server 18765 --bind 127.0.0.1 --directory /tmp/qa-gallery-dist >/tmp/qa-gallery/http.log 2>&1 &
HTTP_PID=$!
cleanup_remote() { kill "$HTTP_PID" 2>/dev/null || true; }
trap cleanup_remote EXIT
sleep 0.6
export SOBERANO_STORE_URL="http://127.0.0.1:18765/registry.json"

bad=0
idx=0
for slug in $THEMES; do
    idx=$((idx + 1))
    nn=$(printf '%02d' "$idx")
    if ! ~/dotfiles/scripts/soberano-theme-rs store install "$slug" --apply >"/tmp/qa-gallery/install-${slug}.log" 2>&1; then
        printf "FAIL %s %-26s | store install failed: %s\n" "$nn" "$slug" "$(tail -n 1 "/tmp/qa-gallery/install-${slug}.log" 2>/dev/null || echo erro)"
        bad=1
        continue
    fi
    # The Store emits a 5s Wayle notification toast (popup-position top-right); wait it out
    # so it never covers TopRight/Fill dashboards in the captured frame.
    sleep 5.8
    active=$(cat ~/.cache/soberano_active_ext_theme.txt 2>/dev/null | tr -d '[:space:]' || true)
    prof_out=$(~/dotfiles/scripts/soberano-dashboard-rs --print-profile 2>/dev/null || true)
    prof=$(printf '%s\n' "$prof_out" | sed -n 's/^profile=//p')
    edge=$(printf '%s\n' "$prof_out" | sed -n 's/^bar_edge=//p')
    expected_prof="$slug"
    [ "$slug" = "acrylic-studio-clean" ] && expected_prof="acrylic-atrium"

    dash_err="/tmp/qa-gallery/dash-${slug}.err"
    : >"$dash_err"
    systemd-run --user --scope --quiet -- sh -c "exec ~/dotfiles/scripts/soberano-dashboard-rs 2>'$dash_err'" >/dev/null 2>&1 &
    dash_wh=""
    for _ in $(seq 1 40); do
        dash_line=$(hyprctl layers 2>/dev/null | grep "soberano-dashboard" | head -n1 || true)
        dash_wh=$(echo "$dash_line" | sed -n "s/.*xywh: [0-9-]* [0-9-]* \([0-9]*\) \([0-9]*\).*/\1x\2/p")
        [ -n "$dash_wh" ] && break
        sleep 0.15
    done
    sleep 1.5
    out="/tmp/qa-gallery/shots/${nn}-${slug}.png"
    shot="ok"
    if ! ~/dotfiles/scripts/soberano-shot-rs --output "$out" >/dev/null 2>&1 || [ ! -s "$out" ]; then
        shot="FAIL"
        bad=1
    fi

    # Close the dashboard through its own socket toggle, then wait for the layer to go away
    ~/dotfiles/scripts/soberano-dashboard-rs >/dev/null 2>&1 || true
    for _ in $(seq 1 20); do
        hyprctl layers 2>/dev/null | grep -q "soberano-dashboard" || break
        sleep 0.1
    done
    pkill -f 'soberano-dashboard-rs$' >/dev/null 2>&1 || true
    sleep 0.25

    errs=$(hyprctl configerrors 2>/dev/null | tr '\n' ' ' | xargs || true)
    gtk_err=$(grep -E -c 'Gtk-CRITICAL|Theme parser error' "$dash_err" 2>/dev/null || true)
    gtk_err=${gtk_err:-0}
    bar_wh=$(hyprctl layers 2>/dev/null | grep "soberano-bar-" | head -n1 | sed -n "s/.*xywh: [0-9-]* [0-9-]* \([0-9]*\) \([0-9]*\).*/\1x\2/p" || true)
    if [ "$active" = "$slug" ] && [ "$prof" = "$expected_prof" ] && [ -n "$dash_wh" ] && [ "$shot" = "ok" ] && [ -z "$errs" ] && [ "$gtk_err" -eq 0 ]; then
        printf "OK   %s %-26s | profile=%-26s | edge=%-6s | bar=%-9s | dash=%-9s | shot=%s | gtk=clean\n" \
            "$nn" "$slug" "$prof" "${edge:-?}" "${bar_wh:-NONE}" "$dash_wh" "$shot"
    else
        printf "FAIL %s %-26s | active=%s | profile=%s (want %s) | edge=%s | bar=%s | dash=%s | shot=%s | errs=%s | gtk_err=%s\n" \
            "$nn" "$slug" "${active:-NONE}" "${prof:-NONE}" "$expected_prof" "${edge:-?}" "${bar_wh:-NONE}" "${dash_wh:-NONE}" "$shot" "${errs:-none}" "$gtk_err"
        bad=1
    fi
done

# Fallback guard: removing the active Store theme restores the base archetype
last=$(printf '%s\n' $THEMES | tail -n1)
if ~/dotfiles/scripts/soberano-theme-rs store remove "$last" >/dev/null 2>&1; then
    sleep 0.7
    fb=$(~/dotfiles/scripts/soberano-dashboard-rs --print-profile 2>/dev/null | sed -n 's/^profile=//p')
    if [ "$fb" = "base" ]; then
        printf "OK   FALLBACK base archetype restaurou após store remove %s\n" "$last"
    else
        printf "FAIL FALLBACK profile=%s após remover %s\n" "${fb:-NONE}" "$last"
        bad=1
    fi
else
    printf "FAIL FALLBACK store remove %s falhou\n" "$last"
    bad=1
fi

# Upgrade guard: roll one installed manifest back to its previous Store version and
# exercise the real `store upgrade` path (registry fetch, SHA-256 check, atomic extract).
up_slug="aero-cockpit"
up_manifest="$HOME/.local/share/soberano/themes/${up_slug}/theme.toml"
if [ -f "$up_manifest" ]; then
    sed -i 's/^version = "3.1.0"/version = "3.0.1"/' "$up_manifest"
    ~/dotfiles/scripts/soberano-theme-rs store upgrade "$up_slug" >"/tmp/qa-gallery/upgrade-${up_slug}.log" 2>&1 || true
    up_ver=$(grep -m1 '^version = ' "$up_manifest" | cut -d'"' -f2)
    if [ "$up_ver" = "3.1.0" ] && grep -q '^\[dashboard\]' "$up_manifest" && grep -q 'profile = "aero-cockpit"' "$up_manifest"; then
        printf "OK   UPGRADE %s 3.0.1 -> %s (SHA-256 ok, [dashboard] preservado)\n" "$up_slug" "$up_ver"
    else
        printf "FAIL UPGRADE %s version=%s\n" "$up_slug" "${up_ver:-NONE}"
        bad=1
    fi
else
    printf "FAIL UPGRADE manifesto ausente: %s\n" "$up_manifest"
    bad=1
fi

kill "$HTTP_PID" 2>/dev/null || true
exit $bad
REMOTE_SH
then
    GALLERY_OK=1
fi
cat "$TMP_VM/gallery.log"

if [ "$GALLERY_OK" -eq 1 ]; then
    pass "25 dashboards capturados com perfil ativo, barra ao vivo, 0 configerrors, fallback base e store upgrade validados"
else
    fail "Um ou mais dashboards falharam na galeria da VM"
fi

mkdir -p "$SHOTS_DIR"
vm_ssh 'tar -C /tmp/qa-gallery/shots -cf - .' | tar -xf - -C "$SHOTS_DIR"
vm_ssh 'tar -C /tmp/qa-gallery -cf - --exclude=shots .' 2>/dev/null | tar -xf - -C "$SHOTS_DIR" 2>/dev/null || true
shot_count=$(find "$SHOTS_DIR" -maxdepth 1 -name '*.png' | wc -l)
if [ "$shot_count" -eq 25 ]; then
    pass "25 screenshots 1920x1080 exportados para $SHOTS_DIR"
else
    fail "Esperados 25 screenshots em $SHOTS_DIR, encontrados $shot_count"
fi

if [ "$GALLERY_OK" -eq 1 ] && [ "$shot_count" -eq 25 ]; then
    exit 0
fi
exit 1
