#!/usr/bin/env bash
# ==============================================================================
# Soberano — Automated Clean-VM End-to-End QA Harness (Arch Linux & CachyOS)
# Verifies static invariants, clean Arch and/or CachyOS KVM installation (including
# real CachyOS repos, pre-installed jack2, fish default shell), all 23 themes inside
# a live Hyprland compositor (0 tray apps, strict Mesa GLSL ES), and live
# wallpaper-driven Matugen color adaptation before tagging a release.
#
# Usage:
#   tools/qa-vm.sh [--distro arch|cachyos|both] [--repo PATH] [--base-qcow PATH] [--port 2224] [--cpu MODEL] [--head] [--static-only] [--screenshots DIR] [--capture-gallery DIR]
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BASE_QCOW="${HOME}/VMs/soberano-test/base-arch.qcow2"
BASE_QCOW_EXPLICIT=false
DISTRO_TARGET="arch"
SSH_PORT="2224"
VM_CPU=""
USE_HEAD=false
STATIC_ONLY=false
SKIP_STATIC=false
KEEP_VM=false
SHOTS_DIR=""
GALLERY_DIR=""

while [ $# -gt 0 ]; do
    case "$1" in
        --distro)          DISTRO_TARGET="$2"; shift 2 ;;
        --repo)            REPO_DIR="$(readlink -f "$2")"; shift 2 ;;
        --base-qcow)       BASE_QCOW="$2"; BASE_QCOW_EXPLICIT=true; shift 2 ;;
        --port)            SSH_PORT="$2"; shift 2 ;;
        --cpu)             VM_CPU="$2"; shift 2 ;;
        --head)            USE_HEAD=true; shift ;;
        --static-only)     STATIC_ONLY=true; shift ;;
        --skip-static)     SKIP_STATIC=true; shift ;;
        --keep-vm)         KEEP_VM=true; shift ;;
        --screenshots)     SHOTS_DIR="$2"; shift 2 ;;
        --capture-gallery) GALLERY_DIR="$2"; shift 2 ;;
        -h|--help)
            sed -n '2,12p' "$0"
            exit 0
            ;;
        *) echo "Opção desconhecida: $1" >&2; exit 2 ;;
    esac
done

case "$DISTRO_TARGET" in
    arch|cachyos|both) ;;
    *) echo "Distro inválida para --distro: '$DISTRO_TARGET' (use arch, cachyos ou both)" >&2; exit 2 ;;
esac

C_G=$'\033[1;32m'; C_R=$'\033[1;31m'; C_Y=$'\033[1;33m'; C_C=$'\033[1;36m'; C_0=$'\033[0m'
PASS_CNT=0
FAIL_CNT=0

pass() { PASS_CNT=$((PASS_CNT + 1)); printf "${C_G}✓ PASS${C_0} %s\n" "$1"; }
fail() { FAIL_CNT=$((FAIL_CNT + 1)); printf "${C_R}✗ FAIL${C_0} %s\n" "$1" >&2; }
step() { printf "\n${C_C}=== %s ===${C_0}\n" "$1"; }

# ------------------------------------------------------------------------------
# PHASE 1: Local Static & Portability Gates
# ------------------------------------------------------------------------------
STATIC_STAGE=""
cleanup_static_stage() {
    [ -n "$STATIC_STAGE" ] && rm -rf "$STATIC_STAGE" 2>/dev/null || true
}
if [ "$SKIP_STATIC" = false ]; then
CHECK_DIR="$REPO_DIR"
if [ "$USE_HEAD" = true ]; then
    STATIC_STAGE="$(mktemp -d /tmp/soberano-qa-head.XXXXXX)"
    trap cleanup_static_stage EXIT
    git -C "$REPO_DIR" archive HEAD | tar -x -C "$STATIC_STAGE"
    CHECK_DIR="$STATIC_STAGE"
fi
step "Fase 1/3 — Validação Estática, Shaders GLSL 300 es, SCSS Matugen e Portabilidade$([ "$USE_HEAD" = true ] && printf ' [HEAD limpo]')"

# 1.1 Shell syntax
sh_bad=0
while IFS= read -r -d '' f; do
    if ! bash -n "$f" 2>/dev/null; then
        fail "bash -n falhou em $f"
        sh_bad=1
    fi
done < <(find "$CHECK_DIR" -maxdepth 4 -type f -name '*.sh' -not -path '*/.git/*' -not -path '*/target/*' -print0)
[ "$sh_bad" -eq 0 ] && pass "Sintaxe bash válida em install.sh e todos os *.sh"

# 1.2 Lua syntax
if command -v luac >/dev/null 2>&1; then
    lua_bad=0
    while IFS= read -r -d '' f; do
        if ! luac -p "$f" 2>/dev/null; then
            fail "luac -p falhou em $f"
            lua_bad=1
        fi
    done < <(find "$CHECK_DIR/config/hypr" -type f -name '*.lua' -print0)
    [ "$lua_bad" -eq 0 ] && pass "Sintaxe Lua válida em config/hypr/**/*.lua"
else
    printf "${C_Y}! SKIP${C_0} luac ausente no host\n"
fi

# 1.3 GLSL ES 300 strict check across all fragment shaders
frag_bad=0
for f in "$CHECK_DIR"/config/hypr/shaders/*.frag; do
    if ! head -n 1 "$f" | grep -qx '#version 300 es'; then
        fail "Shader sem #version 300 es: $(basename "$f")"
        frag_bad=1
    fi
    if grep -qE '\b(texture2D|gl_FragColor|varying)\b' "$f"; then
        fail "Shader contém sintaxe GLSL ES 100 legada: $(basename "$f")"
        frag_bad=1
    fi
done
[ "$frag_bad" -eq 0 ] && pass "Todos os $(ls -1 "$CHECK_DIR"/config/hypr/shaders/*.frag | wc -l) shaders usam #version 300 es puro"

# 1.4 Zero hardcoded non-grayscale colors in Wayle SCSS (guarantees wallpaper color adaptation)
scss_hits=$(grep -rnE '#[0-9a-fA-F]{3,8}|rgba?\([0-9,\. ]+\)' "$CHECK_DIR"/config/wayle/styles/_*.scss \
    | grep -vE 'rgba?\(0,\s*0,\s*0|rgba?\(255,\s*255,\s*255' || true)
if [ -z "$scss_hits" ]; then
    pass "Zero cores fixas hardcoded nos $(ls -1 "$CHECK_DIR"/config/wayle/styles/_*.scss | wc -l) arquivos Wayle _*.scss (100% adaptável ao papel de parede)"
else
    fail "Cores fixas hardcoded encontradas em Wayle SCSS:"
    printf "%s\n" "$scss_hits" >&2
fi

# 1.5 Portable x86-64 binaries and shared libs (0 non-dispatched AVX-512 %zmm instructions)
if command -v objdump >/dev/null 2>&1; then
    bin_bad=0
    for b in "$CHECK_DIR"/scripts/*-rs "$CHECK_DIR"/scripts/soberano-audiod "$CHECK_DIR"/scripts/soberano-polkitd "$CHECK_DIR"/scripts/soberano-eac-sandbox "$CHECK_DIR"/scripts/soberano-eac-helper "$CHECK_DIR"/scripts/*.so; do
        [ -f "$b" ] || continue
        disasm=$(objdump -d "$b" 2>/dev/null || true)
        zmm_lines=$(printf '%s\n' "$disasm" | grep '%zmm' || true)
        [ -z "$zmm_lines" ] && continue
        zmm=$(printf '%s\n' "$zmm_lines" | wc -l)
        # crc32fast >= 1.5 (pulled by image/png/flate2) emits a 26-insn runtime CPUID-dispatched
        # vpclmulqdq kernel even under -C target-cpu=x86-64. Allow ONLY that exact runtime-gated
        # instruction set; reject any generic AVX-512 codegen (vmovaps/vaddps/vpaddd/etc.).
        non_crc_zmm=$(printf '%s\n' "$zmm_lines" | grep -vcE '\b(vpxorq|vmovdqu64|vpbroadcastq|vpclmul[hl]q[hl]qdq|vpternlogq|vextracti32x4)\b' || true)
        has_cpuid=$(printf '%s\n' "$disasm" | grep -cE '\bcpuid\b' || true)
        has_vpclmul=$(printf '%s\n' "$zmm_lines" | grep -cE '\bvpclmul[hl]q[hl]qdq\b' || true)
        if [ "$non_crc_zmm" -eq 0 ] && [ "$has_cpuid" -gt 0 ] && [ "$has_vpclmul" -gt 0 ]; then
            pass "Artefato $(basename "$b") portável ($zmm insns %zmm estritamente em crc32fast vpclmulqdq com guarda CPUID)"
        else
            fail "Artefato $(basename "$b") contém $zmm instruções AVX-512 (%zmm; $non_crc_zmm fora de vpclmulqdq) — recompile com --portable"
            bin_bad=1
        fi
    done
    [ "$bin_bad" -eq 0 ] && pass "Todos os binários e libs Rust em scripts/ são portáveis (0 AVX-512 não-protegido)"
fi

# 1.6 No interactive sudo in keybind hardware scripts or soberano-power-rs (prevents SIGTTIN hang & pam_faillock lockout)
sudo_bad=0
for f in "$CHECK_DIR/scripts/GameMode.sh" "$CHECK_DIR/scripts/soberano-power-profile.sh"; do
    [ -f "$f" ] || continue
    # Strip comments and inspect actual sudo command invocations (must always carry -n; ignore --no-sudo flags)
    bad_lines=$(grep -nE '^[[:space:]]*[^#]*(^|[[:space:];|&])sudo([[:space:]]|$)' "$f" | grep -vE 'sudo[[:space:]]+-n([[:space:]]|$)' || true)
    if [ -n "$bad_lines" ]; then
        fail "sudo interativo (sem -n) em $(basename "$f"): $bad_lines"
        sudo_bad=1
    fi
done
if [ -d "$CHECK_DIR/tools/soberano-power-rs/src" ]; then
    # Every sudo invocation in keybind paths MUST carry "-n"; only TTY-guarded --install-helper is exempt.
    bad_rs=$(grep -rn '"sudo"' "$CHECK_DIR/tools/soberano-power-rs/src" | grep -v '"-n"' | grep -v 'interactive-setup-only' || true)
    if [ -n "$bad_rs" ]; then
        fail "sudo interativo (sem -n) em soberano-power-rs: $bad_rs"
        sudo_bad=1
    fi
fi
[ "$sudo_bad" -eq 0 ] && pass "Zero sudo interativo em keybinds e soberano-power-rs"

# 1.7 No pgrep/pkill -x matching process names longer than 15 chars (Linux /proc/pid/comm limit)
pgrep_bad=0
while IFS= read -r hit; do
    [ -z "$hit" ] && continue
    # Extract the target token immediately after -x (handles shell and Rust ["-x", "name"])
    proc_name=$(printf '%s\n' "$hit" | sed -nE 's/.*-x["'\'',[:space:]]+([A-Za-z0-9._-]+).*/\1/p')
    if [ "${#proc_name}" -gt 15 ]; then
        fail "pgrep/pkill -x com nome >15 chars (${#proc_name} chars: $proc_name): $hit"
        pgrep_bad=1
    fi
done < <(grep -rn --exclude-dir=.target --exclude-dir=.git -E '(pgrep|pkill)[^|;&\n]*-x|"-x",' "$CHECK_DIR/scripts" "$CHECK_DIR/tools" 2>/dev/null \
    | grep -v 'qa-vm.sh' \
    | grep -vE '^[^:]+:[0-9]+:[[:space:]]*(#|//)' || true)
[ "$pgrep_bad" -eq 0 ] && pass "Zero pgrep/pkill -x com nome >15 chars em scripts/ e tools/"

# 1.8 Pacman provider conflict guards in install.sh (jack2 vs pipewire-jack, rustup vs rust)
if grep -q 'pacman -T jack' "$CHECK_DIR/install.sh" && grep -q 'pacman -T rust' "$CHECK_DIR/install.sh" && grep -q 'pacman -T NVIDIA-MODULE' "$CHECK_DIR/install.sh"; then
    pass "install.sh protege provedores conflitantes via pacman -T (jack / rust / NVIDIA-MODULE)"
else
    fail "install.sh sem guarda pacman -T para jack/rust/NVIDIA-MODULE (risco de conflito --noconfirm no CachyOS)"
fi

# 1.9 Zero Python source files, shebangs, or inline python3 calls in scripts/, tools/ and bench/
py_files=$(find "$CHECK_DIR/scripts" "$CHECK_DIR/tools" "$CHECK_DIR/bench" -maxdepth 3 -type f -name '*.py' 2>/dev/null || true)
py_shebangs=$(grep -rlE '^#!.*python' "$CHECK_DIR/scripts" "$CHECK_DIR/tools" "$CHECK_DIR/bench" --exclude-dir=.target 2>/dev/null || true)
py_inline=$(grep -rnE '^[[:space:]]*[^#]*\bpython3?\b' "$CHECK_DIR/scripts" "$CHECK_DIR/bench" 2>/dev/null || true)
if [ -z "$py_files" ] && [ -z "$py_shebangs" ] && [ -z "$py_inline" ]; then
    pass "Zero arquivos, shebangs ou chamadas python3 em scripts/, tools/ e bench/ (100% Rust nativo)"
else
    fail "Python remanescente detectado: files=[$py_files] shebangs=[$py_shebangs] inline=[$py_inline]"
fi

# 1.10 Zero hardcoded developer home paths in runtime scripts, migrations, and Hyprland Lua configs
home_hits=$(grep -rn '/home/viniciusphdu' "$CHECK_DIR/install.sh" "$CHECK_DIR/scripts"/*.sh "$CHECK_DIR/migrations"/*.sh "$CHECK_DIR/config/hypr" 2>/dev/null || true)
if [ -z "$home_hits" ]; then
    pass "Zero caminhos pessoais hardcoded (/home/viniciusphdu) em install.sh, scripts/*.sh, migrations/ e config/hypr/"
else
    fail "Caminho pessoal hardcoded encontrado: $home_hits"
fi

# 1.11 Migrations integrity + soberano-doctor preflight gates present
mig_cnt=$(find "$CHECK_DIR/migrations" -maxdepth 1 -type f -name '[0-9][0-9][0-9][0-9]-*.sh' 2>/dev/null | wc -l)
if [ "$mig_cnt" -ge 11 ] \
    && grep -q -- '--preflight-dotfiles' "$CHECK_DIR/scripts/soberano-doctor.sh" \
    && grep -q -- '--preflight' "$CHECK_DIR/scripts/soberano-sysup-run.sh" \
    && grep -q -- '--preflight-dotfiles' "$CHECK_DIR/scripts/soberano-update.sh"; then
    pass "Migrations ($mig_cnt scripts NNNN-*.sh) e preflight gates (doctor + sysup + update) presentes"
else
    fail "Migrations ($mig_cnt) ou preflight gates ausentes em doctor/sysup/update"
fi

cleanup_static_stage
STATIC_STAGE=""

if [ "$STATIC_ONLY" = true ]; then
    printf "\nResumo estático: %d PASS, %d FAIL\n" "$PASS_CNT" "$FAIL_CNT"
    [ "$FAIL_CNT" -eq 0 ]
    exit $?
fi
fi

# Dual-distro orchestrator: run static once above, then clean Arch + CachyOS sequentially
if [ "$DISTRO_TARGET" = "both" ]; then
    EXTRA_ARCH=(--distro arch --skip-static --repo "$REPO_DIR" --port "$SSH_PORT")
    EXTRA_CACHY=(--distro cachyos --skip-static --repo "$REPO_DIR" --port "$SSH_PORT")
    [ "$BASE_QCOW_EXPLICIT" = true ] && EXTRA_ARCH+=(--base-qcow "$BASE_QCOW")
    [ "$USE_HEAD" = true ] && EXTRA_ARCH+=(--head) && EXTRA_CACHY+=(--head)
    [ -n "$VM_CPU" ] && EXTRA_ARCH+=(--cpu "$VM_CPU") && EXTRA_CACHY+=(--cpu "$VM_CPU")
    [ "$KEEP_VM" = true ] && EXTRA_ARCH+=(--keep-vm) && EXTRA_CACHY+=(--keep-vm)
    if [ -n "$SHOTS_DIR" ]; then
        EXTRA_ARCH+=(--screenshots "$SHOTS_DIR/arch")
        EXTRA_CACHY+=(--screenshots "$SHOTS_DIR/cachyos")
    fi
    [ -n "$GALLERY_DIR" ] && EXTRA_ARCH+=(--capture-gallery "$GALLERY_DIR")
    bash "$0" "${EXTRA_ARCH[@]}"
    bash "$0" "${EXTRA_CACHY[@]}"
    exit 0
fi

# Generic CPU baseline by default (catches leaked AVX-512 / znver5 instructions via real SIGILL):
#   - Arch: Nehalem (x86-64-v2, zero AVX/AVX2/AVX-512)
#   - CachyOS: Haswell-noTSX (x86-64-v3 required by cachyos-v3 repos, zero AVX-512)
if [ -z "$VM_CPU" ]; then
    if [ "$DISTRO_TARGET" = "cachyos" ]; then
        VM_CPU="Haswell-noTSX"
    else
        VM_CPU="Nehalem"
    fi
fi

# Prefer dedicated base-cachyos.qcow2 if user has one; otherwise provision CachyOS on disposable Arch overlay
PROVISION_CACHYOS=false
if [ "$DISTRO_TARGET" = "cachyos" ] && [ "$BASE_QCOW_EXPLICIT" = false ]; then
    if [ -f "${HOME}/VMs/soberano-test/base-cachyos.qcow2" ]; then
        BASE_QCOW="${HOME}/VMs/soberano-test/base-cachyos.qcow2"
    else
        PROVISION_CACHYOS=true
    fi
fi

# ------------------------------------------------------------------------------
# PHASE 2: Disposable Clean Arch / CachyOS KVM Install
# ------------------------------------------------------------------------------
step "Fase 2/3 — Instalação Limpa em VM KVM Descartável [${DISTRO_TARGET^^}] (porta $SSH_PORT)"

for req in qemu-system-x86_64 qemu-img sshpass; do
    if ! command -v "$req" >/dev/null 2>&1; then
        fail "Dependência ausente no host para QA em VM: $req"
        exit 1
    fi
done
if [ ! -f "$BASE_QCOW" ]; then
    fail "Imagem base não encontrada: $BASE_QCOW"
    exit 1
fi

# Place disposable qcow2 overlay on real disk (/var/tmp) rather than tmpfs /tmp so
# package install + S4 swapfile write never hit ENOSPC (which pauses QEMU via werror=enospc).
QA_TMP_BASE="${SOBERANO_QA_TMPDIR:-/var/tmp}"
[ -d "$QA_TMP_BASE" ] && [ -w "$QA_TMP_BASE" ] || QA_TMP_BASE="/tmp"
TMP_VM="$(mktemp -d "${QA_TMP_BASE}/soberano-qa-vm.XXXXXX")"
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
        -name "Soberano-QA-VM" \
        -machine q35,accel=kvm \
        -enable-kvm \
        -cpu "$VM_CPU" \
        -smp 6 \
        -m 4G \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/x64/OVMF_CODE.4m.fd \
        -drive if=pflash,format=raw,file="$TMP_VM/ovmf-vars.fd" \
        -drive if=virtio,format=qcow2,file="$TMP_VM/disk.qcow2" \
        -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:${SSH_PORT}-:22" \
        -device virtio-net-pci,netdev=net0 \
        -device qemu-xhci -device usb-tablet \
        -audiodev none,id=snd0 -device ich9-intel-hda -device hda-duplex,audiodev=snd0 \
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
pass "VM base pronta via SSH na porta $SSH_PORT (alvo: ${DISTRO_TARGET^^} | cpu: $VM_CPU)"
if [ "$VM_CPU" != "host" ]; then
    if vm_bash '! grep -qi "avx512" /proc/cpuinfo'; then
        pass "CPU genérica ativa ($VM_CPU) — 0 flags AVX-512 expostas ao guest (trava real SIGILL contra vazamento znver5)"
    else
        fail "Guest ainda expõe AVX-512 mesmo com -cpu $VM_CPU!"
    fi
fi

if [ "$PROVISION_CACHYOS" = true ]; then
    t_c=$(date +%s)
    if vm_ssh 'bash -s' >"$TMP_VM/cachyos-provision.log" 2>&1 <<'CACHY_PROV'
set -euo pipefail
# Provisiona um ambiente CachyOS real em cima do overlay descartável:
# repositórios oficiais cachyos-v3 + cachyos, jack2 pré-instalado, fish shell padrão e ID=cachyos.
sudo pacman-key --recv-keys F3B607488DB35A47 --keyserver keyserver.ubuntu.com
sudo pacman-key --lsign-key F3B607488DB35A47

sudo tee /etc/pacman.d/cachyos-bootstrap.conf >/dev/null <<'EOF'
[cachyos]
Server = https://mirror.cachyos.org/repo/$arch/$repo
EOF

if ! grep -q '^\[cachyos\]' /etc/pacman.conf; then
    sudo sed -i '/^\[core\]/i Include = /etc/pacman.d/cachyos-bootstrap.conf\n' /etc/pacman.conf
fi
sudo pacman -Sy --noconfirm cachyos-keyring cachyos-mirrorlist cachyos-v3-mirrorlist

# Substitui o bootstrap temporário pelos repositórios oficiais CachyOS v3 + cachyos
sudo sed -i '/cachyos-bootstrap\.conf/d' /etc/pacman.conf
sudo sed -i 's|^Architecture = auto|Architecture = x86_64 x86_64_v3|' /etc/pacman.conf
sudo tee /etc/pacman.d/cachyos-repos.conf >/dev/null <<'EOF'
[cachyos-v3]
Include = /etc/pacman.d/cachyos-v3-mirrorlist
[cachyos-core-v3]
Include = /etc/pacman.d/cachyos-v3-mirrorlist
[cachyos-extra-v3]
Include = /etc/pacman.d/cachyos-v3-mirrorlist
[cachyos]
Include = /etc/pacman.d/cachyos-mirrorlist
EOF
sudo sed -i '/^\[core\]/i Include = /etc/pacman.d/cachyos-repos.conf\n' /etc/pacman.conf

# Baseline real do CachyOS: jack2 (causa raiz do conflito com pipewire-jack), fish e cachyos-settings
sudo pacman -Syu --noconfirm
sudo pacman -S --needed --noconfirm \
    cachyos-settings cachyos-fish-config cachyos-hello \
    fish jack2 pipewire pipewire-pulse pipewire-alsa wireplumber

sudo chsh -s /usr/bin/fish soberano
sudo tee /etc/os-release >/dev/null <<'EOF'
NAME="CachyOS Linux"
PRETTY_NAME="CachyOS"
ID=cachyos
ID_LIKE=arch
BUILD_ID=rolling
ANSI_COLOR="38;2;23;147;209"
HOME_URL="https://cachyos.org/"
EOF
CACHY_PROV
    then
        pass "Ambiente CachyOS real provisionado no overlay em $(( $(date +%s) - t_c ))s (repositórios cachyos-v3 + jack2 + fish + ID=cachyos)"
    else
        fail "Falha ao provisionar ambiente CachyOS! Últimas 30 linhas de $TMP_VM/cachyos-provision.log:"
        tail -n 30 "$TMP_VM/cachyos-provision.log" >&2
        exit 1
    fi
fi

# Stage clean release snapshot (strict HEAD when --head is set; otherwise HEAD + modified non-runtime files)
STAGE_DIR="$TMP_VM/dotfiles-stage"
mkdir -p "$STAGE_DIR"
git -C "$REPO_DIR" archive HEAD | tar -x -C "$STAGE_DIR"
if [ "$USE_HEAD" = false ]; then
    while IFS= read -r -d '' entry; do
        rel="${entry:3}"
        case "$rel" in
            config/hypr/config/monitors.lua|config/fish/fish_variables|config/hypr/config/hardware.lua|config/btop/btop.conf|config/btop/themes/matugen.theme|config/fuzzel/colors.ini|config/fuzzel/fuzzel.ini|config/hypr/config/animations.lua|config/hypr/config/colors_dynamic.lua|config/hypr/config/gaps_dynamic.lua|config/kitty/kitty.conf|config/kitty/themes/matugen.conf|config/wayle/config.toml|config/wayle/styles/index.scss|config/wayle/styles/_theme_font.scss) continue ;;
        esac
        if [ -f "$REPO_DIR/$rel" ]; then
            mkdir -p "$STAGE_DIR/$(dirname "$rel")"
            cp -a "$REPO_DIR/$rel" "$STAGE_DIR/$rel"
        elif [ ! -e "$REPO_DIR/$rel" ]; then
            rm -f "$STAGE_DIR/$rel"
        fi
    done < <(git -C "$REPO_DIR" status --porcelain -uall -z)
fi
tar -C "$STAGE_DIR" -cf - . | vm_ssh "bash -c 'rm -rf ~/dotfiles && mkdir -p ~/dotfiles && tar -xf - -C ~/dotfiles && cd ~/dotfiles && git init -q -b main && git config user.name qa && git config user.email qa@local && git add -A && git commit -q -m baseline'"

t0=$(date +%s)
if vm_ssh "bash -lc 'cd ~/dotfiles && TERM=xterm-kitty ./install.sh --auto'" >"$TMP_VM/install.log" 2>&1; then
    dt=$(( $(date +%s) - t0 ))
    pass "Instalação limpa [${DISTRO_TARGET^^}] (TERM=xterm-kitty ./install.sh --auto) concluída em ${dt}s (exit 0)"
else
    fail "Instalação limpa [${DISTRO_TARGET^^}] falhou! Últimas 30 linhas de $TMP_VM/install.log:"
    tail -n 30 "$TMP_VM/install.log" >&2
    exit 1
fi

if [ "$DISTRO_TARGET" = "cachyos" ]; then
    if vm_ssh "bash -lc 'pacman -Qq jack2 >/dev/null 2>&1 && grep -q \"ID=cachyos\" /etc/os-release && pacman -Qq hyprland >/dev/null 2>&1 && ! pacman -Qq wayle-bin >/dev/null 2>&1 && test -x ~/dotfiles/scripts/soberano-bar-rs'"; then
        pass "CachyOS: jack2 preservado sem conflito com pipewire-jack + hyprland e soberano-bar-rs ativos (0 wayle-bin)"
    else
        fail "CachyOS: estado pós-instalação inesperado (jack2/hyprland/soberano-bar-rs)"
    fi
fi

# Post-install headless invariants
if vm_bash 'systemctl is-enabled greetd.service | grep -qx enabled && [ -f /etc/greetd/config.toml ] && [ -f /etc/greetd/soberano-greeter-hyprland.lua ] && [ -x /usr/local/bin/soberano-greeter ] && [ -x /usr/local/libexec/soberano-greeter-run ] && [ -d /var/cache/soberano-greeter ]'; then
    pass "greetd + Soberano Greeter (WGSL 60 FPS + fallback tuigreet) habilitados com cache /var/cache/soberano-greeter"
else
    fail "greetd + Soberano Greeter não configurados corretamente"
fi

# Safe DM upgrade migration test (competing sddm.service stub -> headless preserve, interactive keep [1], interactive replace [2] + cleanup)
if vm_bash '
set -e
sudo systemctl disable greetd.service >/dev/null 2>&1 || true
sudo tee /etc/systemd/system/sddm.service >/dev/null << "UNIT"
[Unit]
Description=QA Simulated SDDM
[Service]
Type=oneshot
ExecStart=/bin/true
[Install]
WantedBy=multi-user.target
Alias=display-manager.service
UNIT
sudo systemctl daemon-reload
sudo systemctl enable sddm.service >/dev/null 2>&1
# 1) Non-interactive MUST NOT clobber competing DM
bash ~/dotfiles/scripts/soberano-setup-greeter.sh --non-interactive >/dev/null
systemctl is-enabled sddm.service | grep -qx enabled
! systemctl is-enabled greetd.service >/dev/null 2>&1
# 2) Interactive choice [1] MUST keep competing DM untouched
printf "1\n" | SOBERANO_GREETER_FORCE_TTY=1 timeout 20 bash ~/dotfiles/scripts/soberano-setup-greeter.sh --interactive-migrate >/dev/null
systemctl is-enabled sddm.service | grep -qx enabled
! systemctl is-enabled greetd.service >/dev/null 2>&1
# 3) Interactive choice [2] MUST safely disable sddm, enable greetd, and pass --check
printf "2\n" | SOBERANO_GREETER_FORCE_TTY=1 timeout 30 bash ~/dotfiles/scripts/soberano-setup-greeter.sh --interactive-migrate >/dev/null
! systemctl is-enabled sddm.service >/dev/null 2>&1
systemctl is-enabled greetd.service | grep -qx enabled
bash ~/dotfiles/scripts/soberano-setup-greeter.sh --check
# Cleanup synthetic stub
sudo rm -f /etc/systemd/system/sddm.service
sudo systemctl daemon-reload
'; then
    pass "Migração segura de DM validada em systemd real (non-interactive preserva SDDM, [1] mantém SDDM, [2] troca atomicamente para Soberano Greeter)"
else
    fail "Falha no teste de migração segura de DM (soberano-setup-greeter.sh)"
fi

if vm_bash '
set -euo pipefail
# Safe interactive legacy package retirement test (decline keeps pkg, accept removes pkg via pacman -Rns)
sudo pacman -S --needed --noconfirm slurp >/dev/null
[ "$(~/dotfiles/scripts/soberano-cleanup-legacy.sh --list 2>/dev/null | paste -sd, -)" = "slurp" ]
printf "n\n" | SOBERANO_CLEANUP_FORCE_TTY=1 ~/dotfiles/scripts/soberano-cleanup-legacy.sh --only all >/dev/null 2>&1 || true
pacman -Qq slurp >/dev/null 2>&1
printf "s\n" | SOBERANO_CLEANUP_FORCE_TTY=1 ~/dotfiles/scripts/soberano-cleanup-legacy.sh --only slurp >/dev/null 2>&1
! pacman -Qq slurp >/dev/null 2>&1
# Safe interactive strict orphan cleanup test (pacman -Qdtq; decline keeps pkg, accept removes via pacman -Rns)
sudo pacman -S --needed --asdeps --noconfirm dos2unix >/dev/null
~/dotfiles/scripts/soberano-cleanup-orphans.sh --list 2>/dev/null | grep -qx dos2unix
printf "n\n" | SOBERANO_CLEANUP_FORCE_TTY=1 ~/dotfiles/scripts/soberano-cleanup-orphans.sh >/dev/null 2>&1 || true
pacman -Qq dos2unix >/dev/null 2>&1
printf "s\n" | SOBERANO_CLEANUP_FORCE_TTY=1 ~/dotfiles/scripts/soberano-cleanup-orphans.sh >/dev/null 2>&1
! pacman -Qq dos2unix >/dev/null 2>&1
'; then
    pass "Aposentadoria interativa de legados e limpeza de órfãos estritos validadas (recusar mantém, aceitar remove com pacman -Rns)"
else
    fail "Falha no teste interativo de legados ou órfãos (soberano-cleanup-legacy.sh / soberano-cleanup-orphans.sh)"
fi

if vm_bash '[ "$(systemctl --user is-active soberano-bar.service 2>/dev/null || true)" != "active" ]'; then
    pass "soberano-bar.service permaneceu inativo após install via SSH (zero processo zumbi fora do Wayland)"
else
    fail "soberano-bar.service iniciou indevidamente durante instalação SSH!"
fi

if vm_bash 'WAYLAND_DISPLAY="" DISPLAY="" ~/dotfiles/scripts/soberano-launcher-rs --version >/dev/null 2>&1 && WAYLAND_DISPLAY="" DISPLAY="" ~/dotfiles/scripts/soberano-shot-rs --version >/dev/null 2>&1 && WAYLAND_DISPLAY="" DISPLAY="" ~/dotfiles/scripts/soberano-polkitd --version >/dev/null 2>&1 && WAYLAND_DISPLAY="" DISPLAY="" ~/dotfiles/scripts/soberano-polkit-rs --version >/dev/null 2>&1 && WAYLAND_DISPLAY="" DISPLAY="" ~/dotfiles/scripts/soberano-session-rs --version >/dev/null 2>&1 && WAYLAND_DISPLAY="" DISPLAY="" ~/dotfiles/scripts/soberano-bar-rs --check >/dev/null 2>&1 && systemctl --user is-enabled soberano-polkit.service 2>/dev/null | grep -qx enabled && systemctl --user is-enabled soberano-bar.service 2>/dev/null | grep -qx enabled && grep -q "soberano-polkitd" ~/.config/systemd/user/soberano-polkit.service'; then
    pass "Ferramentas nativas (bar, launcher, shot, polkitd+polkit-rs, session) executam limpas e units systemd estão habilitadas"
else
    fail "Falha na verificação das novas ferramentas nativas (bar/launcher/shot/polkitd/session)"
fi

if vm_bash 'grep -q "no_hardware_cursors = 1" ~/dotfiles/config/hypr/config/hardware.lua && Hyprland --verify-config 2>&1 | grep -qx "config ok"'; then
    pass "hardware.lua gerou no_hardware_cursors = 1 e Hyprland --verify-config retornou config ok"
else
    fail "Falha na validação de hardware.lua ou Hyprland --verify-config:"
    vm_bash 'cat ~/dotfiles/config/hypr/config/hardware.lua; Hyprland --verify-config 2>&1 | tail -n 15' >&2 || true
fi

if vm_bash '[ "$(stat -c %u:%g:%a /usr/local/libexec/soberano-power-helper 2>/dev/null)" = "0:0:755" ] && sudo test -f /etc/sudoers.d/50-soberano-power && sudo visudo -cf /etc/sudoers.d/50-soberano-power >/dev/null 2>&1'; then
    pass "Helper root /usr/local/libexec/soberano-power-helper (0:0:755) + sudoers validado com visudo"
else
    fail "Helper root /usr/local/libexec/soberano-power-helper ou /etc/sudoers.d/50-soberano-power ausente/inválido"
fi

# Doctor preflight gates, JSON output, synthetic db.lck blocker, migrations baseline, shell/TTY portability & real soberano-update simulation
PREFLIGHT_UPD_REPORT=$(vm_bash '
set -euo pipefail
# 1) Doctor preflight + JSON + dotfiles preflight (exit 0 = 0 FAIL)
~/dotfiles/scripts/soberano-doctor.sh --preflight >/dev/null
~/dotfiles/scripts/soberano-doctor.sh --preflight-dotfiles --quiet >/dev/null
~/dotfiles/scripts/soberano-doctor.sh --preflight --json | python3 -m json.tool >/dev/null

# 2) Synthetic pacman db.lck MUST block preflight with non-zero exit
sudo touch /var/lib/pacman/db.lck
lck_rc=0
~/dotfiles/scripts/soberano-doctor.sh --preflight --quiet >/dev/null 2>&1 || lck_rc=$?
sudo rm -f /var/lib/pacman/db.lck
[ "$lck_rc" -ne 0 ]
~/dotfiles/scripts/soberano-doctor.sh --preflight --quiet >/dev/null

# 3) Migrations baseline (0 pending bullets) + sysup dry-run + raw TTY + fish shell compatibility
mig_out=$(~/dotfiles/scripts/soberano-migrate.sh --list 2>&1)
! printf "%s\n" "$mig_out" | grep -q "^• "
printf "%s\n" "$mig_out" | grep -q "0011-soberano-files-ecosystem"
TERM=linux ~/dotfiles/scripts/soberano-sysup-run.sh --dry-run >/dev/null
if command -v fish >/dev/null 2>&1; then
    fish -c "~/dotfiles/scripts/soberano-doctor.sh --preflight --quiet; and ~/dotfiles/scripts/soberano-sysup-run.sh --dry-run >/dev/null"
fi

# 4) Real soberano-update.sh upgrade simulation with local bare upstream + dirty runtime files
rm -rf /tmp/qa-upstream.git /tmp/qa-up-work
git clone -q --bare ~/dotfiles /tmp/qa-upstream.git
git -C ~/dotfiles remote remove origin 2>/dev/null || true
git -C ~/dotfiles remote add origin /tmp/qa-upstream.git
git -C ~/dotfiles fetch -q origin
git -C ~/dotfiles branch --set-upstream-to=origin/main main >/dev/null
git clone -q /tmp/qa-upstream.git /tmp/qa-up-work
git -C /tmp/qa-up-work config user.name qa
git -C /tmp/qa-up-work config user.email qa@local
printf "qa-upgrade-verified\n" > /tmp/qa-up-work/docs/.qa-update-ok
git -C /tmp/qa-up-work add docs/.qa-update-ok
git -C /tmp/qa-up-work commit -q -m "qa: synthetic upstream update"
git -C /tmp/qa-up-work push -q origin main
# Dirty local runtime files just like a real user machine
printf "\n-- QA_LOCAL_MONITOR_MARKER\n" >> ~/dotfiles/config/hypr/config/monitors.lua
printf "\n-- QA_LOCAL_COLOR_MARKER\n" >> ~/dotfiles/config/hypr/config/colors_dynamic.lua
~/dotfiles/scripts/soberano-update.sh --background >/tmp/qa-update-sim.log 2>&1
[ -f ~/dotfiles/docs/.qa-update-ok ]
grep -q "QA_LOCAL_MONITOR_MARKER" ~/dotfiles/config/hypr/config/monitors.lua
# Clean synthetic upstream commit & markers before Phase 3
git -C ~/dotfiles reset --hard HEAD~1 >/dev/null
sed -i "/QA_LOCAL_MONITOR_MARKER/d" ~/dotfiles/config/hypr/config/monitors.lua
sed -i "/QA_LOCAL_COLOR_MARKER/d" ~/dotfiles/config/hypr/config/colors_dynamic.lua
git -C ~/dotfiles remote remove origin 2>/dev/null || true
rm -rf /tmp/qa-upstream.git /tmp/qa-up-work /tmp/qa-update-sim.log
echo "PREFLIGHT_UPD_OK lck_rc=$lck_rc"
' 2>&1) && {
    pass "Doctor (--preflight / --json / db.lck), migrations (0001..0011), fish/TTY e simulação real de soberano-update.sh validados"
} || {
    printf "%s\n" "$PREFLIGHT_UPD_REPORT" >&2
    fail "Falha na validação de doctor preflight / migrations / fish / soberano-update.sh"
}

# ------------------------------------------------------------------------------
# PHASE 3: Real greetd + start-hyprland Graphical Session + 23 Themes + Adaptation
# ------------------------------------------------------------------------------
step "Fase 3/3 — Sessão Real via greetd + start-hyprland na VM [${DISTRO_TARGET^^}]: 23 Temas + Adaptação de Cores"

vm_bash '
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
systemctl --user status soberano-bar.service --no-pager >&2 || true
exit 1
' && pass "Primeiro boot real via greetd -> start-hyprland -> autostart.lua subiu Soberano Bar (Rust) e awww sozinhos" || {
    fail "Falha no boot gráfico real via greetd + start-hyprland"
    exit 1
}

# Test all 23 themes via systemd-run --user --scope (exact dashboard cgroup escape path)
THEME_REPORT=$(vm_bash '
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -1t "$XDG_RUNTIME_DIR/hypr" | head -n1)
export WAYLAND_DISPLAY=$(ls -1 "$XDG_RUNTIME_DIR"/wayland-* | grep -v "\.lock$" | head -n1 | xargs -r basename)
bad=0
for t in $(seq 1 23); do
    systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme.sh "$t" >/dev/null 2>&1 || true
    sleep 1.0
    bar_line=$(hyprctl layers 2>/dev/null | grep "soberano-bar-" | head -n1 || true)
    wh=$(echo "$bar_line" | sed -n "s/.*xywh: [0-9-]* [0-9-]* \([0-9]*\) \([0-9]*\).*/\1x\2/p")
    bw="${wh%x*}"; bh="${wh#*x}"
    errs=$(hyprctl configerrors 2>/dev/null | tr "\n" " " | xargs || true)
    wp_state=$(cat ~/.cache/soberano_wallpaper.txt 2>/dev/null || true)
    awww_out=$(awww query 2>/dev/null || true)
    ok_bar=0
    if [ -n "$bw" ] && [ -n "$bh" ] && [ "$bw" -ge 36 ] && [ "$bh" -ge 36 ]; then
        ok_bar=1
    fi
    ok_wp=0
    if [ -n "$wp_state" ] && echo "$awww_out" | grep -Fq "$(basename "$wp_state")"; then
        ok_wp=1
    fi
    if [ "$ok_bar" -eq 1 ] && [ "$ok_wp" -eq 1 ] && [ -z "$errs" ]; then
        printf "OK   Theme %2d | bar=%-10s | wp=%-35s | glsl=ok\n" "$t" "$wh" "$(basename "$wp_state")"
    else
        printf "FAIL Theme %2d | bar=%-10s | wp_match=%d | errs=%s\n" "$t" "${wh:-NONE}" "$ok_wp" "${errs:-none}"
        bad=1
    fi
done
exit $bad
' 2>&1) && {
    printf "%s\n" "$THEME_REPORT"
    pass "Todos os 23 temas renderizaram barra real (>=36px), aplicaram wallpaper e passaram com 0 erros GLSL"
} || {
    printf "%s\n" "$THEME_REPORT" >&2
    fail "Um ou mais dos 23 temas falharam no check ao vivo da VM"
}

# Verify Rust HUD (soberano-theme-hud) + Rust Dashboard (soberano-dashboard) on the 5 new creative themes (19..23)
# and optionally capture real 1920x1080 showcase screenshots via grim.
CAPTURE_FLAG=0
[ -n "$SHOTS_DIR" ] && CAPTURE_FLAG=1
HUD_DASH_REPORT=$(vm_ssh "env CAPTURE_FLAG=$CAPTURE_FLAG bash -s" <<'REMOTE_SH'
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -1t "$XDG_RUNTIME_DIR/hypr" | head -n1)
export WAYLAND_DISPLAY=$(ls -1 "$XDG_RUNTIME_DIR"/wayland-* | grep -v "\.lock$" | head -n1 | xargs -r basename)
mkdir -p /tmp/qa-shots
bad=0
declare -A SLUGS=(
    [19]="chronos-astrolabe"
    [20]="radar-sonar"
    [21]="origami-paper"
    [22]="synthwave-tape"
    [23]="biolum-reef"
)
for t in 19 20 21 22 23; do
    systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme.sh "$t" >/dev/null 2>&1 || true
    if [ "$CAPTURE_FLAG" -eq 1 ]; then
        sleep 6.2
    else
        sleep 1.4
    fi
    hud_line=$(hyprctl layers 2>/dev/null | grep "soberano-theme-hud" | head -n1 || true)
    hud_wh=$(echo "$hud_line" | sed -n "s/.*xywh: [0-9-]* [0-9-]* \([0-9]*\) \([0-9]*\).*/\1x\2/p")
    hw="${hud_wh%x*}"; hh="${hud_wh#*x}"

    # Open Rust GTK4 Dashboard and confirm overlay layer renders
    systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-dashboard-rs >/dev/null 2>&1 &
    dash_wh=""
    for _ in $(seq 1 25); do
        dash_line=$(hyprctl layers 2>/dev/null | grep "soberano-dashboard" | head -n1 || true)
        dash_wh=$(echo "$dash_line" | sed -n "s/.*xywh: [0-9-]* [0-9-]* \([0-9]*\) \([0-9]*\).*/\1x\2/p")
        if [ -n "$dash_wh" ]; then
            break
        fi
        sleep 0.15
    done
    sleep 1.2

    shot_status="skip"
    if [ "$CAPTURE_FLAG" -eq 1 ]; then
        out="/tmp/qa-shots/tema-${SLUGS[$t]}.png"
        if ~/dotfiles/scripts/soberano-shot-rs --output "$out" >/dev/null 2>&1 && [ -s "$out" ]; then
            shot_status="ok"
        else
            shot_status="FAIL"
            bad=1
        fi
    fi

    # Close dashboard via socket toggle
    ~/dotfiles/scripts/soberano-dashboard-rs >/dev/null 2>&1 || true
    sleep 0.4

    ok_hud=0
    if [ -n "$hw" ] && [ -n "$hh" ] && [ "$hw" -ge 18 ] && [ "$hh" -ge 18 ]; then
        ok_hud=1
    fi
    ok_dash=0
    if [ -n "$dash_wh" ]; then
        ok_dash=1
    fi
    if [ "$ok_hud" -eq 1 ] && [ "$ok_dash" -eq 1 ] && [ "$shot_status" != "FAIL" ]; then
        printf "OK   Theme %2d | hud=%-10s | dash=%-10s | shot=%s\n" "$t" "$hud_wh" "$dash_wh" "$shot_status"
    else
        printf "FAIL Theme %2d | hud=%-10s | dash=%-10s | shot=%s\n" "$t" "${hud_wh:-NONE}" "${dash_wh:-NONE}" "$shot_status"
        bad=1
    fi
done

# Verify new GTK4 Visual Theme Studio (`soberano-theme-rs`) morphs across themes and captures UI shots
capture_studio() {
    local out_name="$1"
    systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme-rs >/dev/null 2>&1 &
    local swh=""
    for _ in $(seq 1 30); do
        local st_line=$(hyprctl layers 2>/dev/null | grep "soberano-theme-studio" | head -n1 || true)
        swh=$(echo "$st_line" | sed -n "s/.*xywh: [0-9-]* [0-9-]* \([0-9]*\) \([0-9]*\).*/\1x\2/p")
        [ -n "$swh" ] && break
        sleep 0.15
    done
    sleep 2.2
    if [ "$CAPTURE_FLAG" -eq 1 ] && [ -n "$swh" ]; then
        ~/dotfiles/scripts/soberano-shot-rs --output "/tmp/qa-shots/${out_name}.png" >/dev/null 2>&1 || bad=1
    fi
    ~/dotfiles/scripts/soberano-theme-rs >/dev/null 2>&1 || true
    sleep 0.4
    echo "$swh"
}

studio_wh=$(capture_studio "ferramenta-temas")

# Helper to open, verify surface, optionally screenshot, and close any GTK4 tool
capture_layer_tool() {
    local cmd="$1" ns="$2" out_name="$3" close_cmd="$4" max_tries="${5:-30}" settle="${6:-1.4}"
    systemd-run --user --scope --quiet -- $cmd >/dev/null 2>&1 &
    local twh=""
    for _ in $(seq 1 "$max_tries"); do
        local ln=$(hyprctl layers 2>/dev/null | grep "$ns" | head -n1 || true)
        twh=$(echo "$ln" | sed -n "s/.*xywh: [0-9-]* [0-9-]* \([0-9]*\) \([0-9]*\).*/\1x\2/p")
        [ -n "$twh" ] && break
        sleep 0.15
    done
    sleep "$settle"
    if [ "$CAPTURE_FLAG" -eq 1 ] && [ -n "$twh" ] && [ -n "$out_name" ]; then
        ~/dotfiles/scripts/soberano-shot-rs --output "/tmp/qa-shots/${out_name}.png" >/dev/null 2>&1 || bad=1
    fi
    $close_cmd >/dev/null 2>&1 || true
    sleep 0.35
    echo "$twh"
}

# Verify morphed GTK4 suite on Biolum Reef (22px organic membrane)
kb_bio=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-keybinds-rs" "soberano-keybinds" "suite-keybinds-biolum" "$HOME/dotfiles/scripts/soberano-keybinds-rs")
hw_bio=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-hardware-menu-rs" "soberano-hardware-menu" "suite-hardware-biolum" "$HOME/dotfiles/scripts/soberano-hardware-menu-rs")

# Switch to sharp 0px Origami Paper (Theme 21) and verify morph across Studio + GTK4 suite
systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme.sh 21 >/dev/null 2>&1 || true
if [ "$CAPTURE_FLAG" -eq 1 ]; then sleep 6.0; else sleep 1.4; fi
studio_origami_wh=$(capture_studio "ferramenta-temas-origami")
kb_ori=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-keybinds-rs" "soberano-keybinds" "suite-keybinds-origami" "$HOME/dotfiles/scripts/soberano-keybinds-rs")
hw_ori=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-hardware-menu-rs" "soberano-hardware-menu" "suite-hardware-origami" "$HOME/dotfiles/scripts/soberano-hardware-menu-rs")
sys_ori=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-sysup-rs" "soberano-sysup" "suite-sysup-origami" "$HOME/dotfiles/scripts/soberano-sysup-rs")
wp_ori=$(capture_layer_tool "$HOME/dotfiles/scripts/wallpaper-picker-rs" "soberano-wallpaper-picker" "suite-wallpaper-origami" "pkill -f wallpaper-picker-rs" 40)
wp_ws=$(capture_layer_tool "$HOME/dotfiles/scripts/wallpaper-picker-rs --workshop" "soberano-wallpaper-picker" "suite-wallpaper-workshop" "pkill -f wallpaper-picker-rs" 40 3.2)
ov_ori=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-overview.sh" "soberano-overview-rs" "suite-overview-origami" "$HOME/dotfiles/scripts/soberano-overview.sh")
pkill -f '^/.*soberano-overview-rs$' >/dev/null 2>&1 || true
ln_ori=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-launcher-rs" "soberano-launcher" "suite-launcher-origami" "$HOME/dotfiles/scripts/soberano-launcher-rs")
# Verify ALL 20 structural launcher layouts render cleanly within 1920x1080 bounds on generic CPU
ln_all_ok=0
ln_all_fail=""
for ly in spotlight gnome-grid start-tray android-drawer split-inspector dock-rail command-bar bento-deck terminal-deck corner-pad right-sheet halo-search stage-hero category-hub dual-shelf dynamic-island arcade-strip radial-orbit tactical-hud bottom-strip; do
    lwh=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-launcher-rs --layout $ly" "soberano-launcher" "" "pkill -f soberano-launcher-rs" 25 0.25)
    lw="${lwh%x*}"; lh="${lwh#*x}"
    if [ -n "$lw" ] && [ -n "$lh" ] && [ "$lw" -gt 0 ] && [ "$lh" -gt 0 ] && [ "$lw" -le 1920 ] && [ "$lh" -le 1080 ]; then
        ln_all_ok=$((ln_all_ok + 1))
    else
        ln_all_fail="${ln_all_fail}${ly}(${lwh:-NONE}) "
        bad=1
    fi
done
if [ "$ln_all_ok" -eq 20 ]; then
    printf "OK   Launcher | all 20/20 structural layouts rendered within 1920x1080\n"
else
    printf "FAIL Launcher | %d/20 ok; failed: %s\n" "$ln_all_ok" "$ln_all_fail"
fi
if [ "$CAPTURE_FLAG" -eq 1 ]; then
    capture_layer_tool "$HOME/dotfiles/scripts/soberano-theme-rs menu" "soberano-theme-studio" "suite-studio-menu" "pkill -f soberano-theme-rs" 35 1.2 >/dev/null
    capture_layer_tool "$HOME/dotfiles/scripts/soberano-launcher-rs --layout category-hub --material acrylic" "soberano-launcher" "suite-launcher-category" "pkill -f soberano-launcher-rs" 30 0.9 >/dev/null
    capture_layer_tool "$HOME/dotfiles/scripts/soberano-launcher-rs --layout dual-shelf --material clay" "soberano-launcher" "suite-launcher-shelf" "pkill -f soberano-launcher-rs" 30 0.9 >/dev/null
    capture_layer_tool "$HOME/dotfiles/scripts/soberano-launcher-rs --layout dynamic-island --material acrylic" "soberano-launcher" "suite-launcher-island" "pkill -f soberano-launcher-rs" 30 0.9 >/dev/null
    capture_layer_tool "$HOME/dotfiles/scripts/soberano-launcher-rs --layout arcade-strip --material neon" "soberano-launcher" "suite-launcher-arcade" "pkill -f soberano-launcher-rs" 30 0.9 >/dev/null
    capture_layer_tool "$HOME/dotfiles/scripts/soberano-launcher-rs --layout radial-orbit --material wireframe" "soberano-launcher" "suite-launcher-radial" "pkill -f soberano-launcher-rs" 30 0.9 >/dev/null
    capture_layer_tool "$HOME/dotfiles/scripts/soberano-launcher-rs --layout tactical-hud --material phosphor" "soberano-launcher" "suite-launcher-tactical" "pkill -f soberano-launcher-rs" 30 0.9 >/dev/null
    capture_layer_tool "$HOME/dotfiles/scripts/soberano-launcher-rs --layout bottom-strip --material clay" "soberano-launcher" "suite-launcher-bottom" "pkill -f soberano-launcher-rs" 30 0.9 >/dev/null
fi
ss_ori=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-session-rs" "soberano-session" "suite-session-origami" "$HOME/dotfiles/scripts/soberano-session-rs")
pk_ori=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-polkit-rs --preview" "soberano-polkit" "suite-polkit-origami" "pkill -f soberano-polkit-rs.*--preview")
gr_ori=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-lock-rs --greeter-preview" "soberano-greeter" "suite-greeter-origami" "pkill -f soberano-lock-rs.*--greeter-preview" 35 1.8)
polkit_svc=$(systemctl --user is-active soberano-polkit.service 2>/dev/null || true)
[ -z "$polkit_svc" ] && polkit_svc="inactive"

# Verify Display Picker (regular Hyprland client window) live morph
systemd-run --user --scope --quiet -- ~/dotfiles/scripts/display-picker-rs >/dev/null 2>&1 &
dp_ori=""
for _ in $(seq 1 30); do
    if hyprctl clients 2>/dev/null | grep -qi "Soberano Display Manager\|display-picker"; then
        dp_ori="ok"
        break
    fi
    sleep 0.15
done
sleep 1.2
if [ "$CAPTURE_FLAG" -eq 1 ] && [ -n "$dp_ori" ]; then
    ~/dotfiles/scripts/soberano-shot-rs --output "/tmp/qa-shots/suite-display-origami.png" >/dev/null 2>&1 || bad=1
fi
pkill -f display-picker-rs >/dev/null 2>&1 || true
sleep 0.35

if [ -n "$studio_wh" ] && [ -n "$studio_origami_wh" ]; then
    printf "OK   Studio   | biolum=%-10s | origami=%-10s | morph=ok\n" "$studio_wh" "$studio_origami_wh"
else
    printf "FAIL Studio   | biolum=%-10s | origami=%-10s\n" "${studio_wh:-NONE}" "${studio_origami_wh:-NONE}"
    bad=1
fi
if [ -n "$kb_bio" ] && [ -n "$hw_bio" ] && [ -n "$kb_ori" ] && [ -n "$hw_ori" ] && [ -n "$sys_ori" ] && [ -n "$wp_ori" ] && [ -n "$wp_ws" ] && [ -n "$ov_ori" ] && [ -n "$dp_ori" ] && [ -n "$ln_ori" ] && [ -n "$ss_ori" ] && [ -n "$pk_ori" ] && [ -n "$gr_ori" ] && [ "$polkit_svc" = "active" ]; then
    printf "OK   GTK4Suite| kb=%s/%s | hw=%s/%s | sys=%s | wp=%s | ws=%s | ov=%s | disp=%s | ln=%s | sess=%s | polkit=%s(%s) | greeter=%s\n" "$kb_bio" "$kb_ori" "$hw_bio" "$hw_ori" "$sys_ori" "$wp_ori" "$wp_ws" "$ov_ori" "$dp_ori" "$ln_ori" "$ss_ori" "$pk_ori" "$polkit_svc" "$gr_ori"
else
    printf "FAIL GTK4Suite| kb=%s/%s | hw=%s/%s | sys=%s | wp=%s | ws=%s | ov=%s | disp=%s | ln=%s | sess=%s | polkit=%s(%s) | greeter=%s\n" "${kb_bio:-NONE}" "${kb_ori:-NONE}" "${hw_bio:-NONE}" "${hw_ori:-NONE}" "${sys_ori:-NONE}" "${wp_ori:-NONE}" "${wp_ws:-NONE}" "${ov_ori:-NONE}" "${dp_ori:-NONE}" "${ln_ori:-NONE}" "${ss_ori:-NONE}" "${pk_ori:-NONE}" "$polkit_svc" "${gr_ori:-NONE}"
    bad=1
fi

# Verify GitHub Theme Store end-to-end (pack-theme.sh -> local HTTP registry -> Studio Loja tab -> SHA-256 install/apply -> remove)
rm -rf /tmp/qa-store-src /tmp/qa-store-dist
mkdir -p /tmp/qa-store-src
cp -f ~/dotfiles/wallpapers/Origami-Paper.webp /tmp/qa-store-src/wallpaper.webp
cat > /tmp/qa-store-src/bar.scss <<'SCSS'
/* External Store theme test partial (100% Matugen adaptive, zero hardcoded hex) */
.bar {
    border-right: 2px solid var(--accent);
}
SCSS
cat > /tmp/qa-store-src/theme.toml <<'TOML'
schema = 1
slug = "dual-obsidian"
name = "Dual Obsidian"
tagline = "Trilho Esquerdo + Fita Direita • Dual-Edge"
author = "Soberano QA"
version = "1.0.0"
tags = ["dual-edge", "vertical", "monolith"]
base_theme_id = 21
base_preset = 24
matugen_scheme = "fidelity"
matugen_contrast = "0.0"
anim_profile = "11. Origami-Fold"
sound_slug = "origami"
icon_theme = "Papirus-Dark"
cursor_theme = "Soberano-Origami"
wallpaper = "wallpaper.webp"
bar_scss = "bar.scss"
shader = "off"
rounding = 0
border_size = 2

[ui]
texture_preset = 21
shell_radius = 0
card_radius = 0
control_radius = 0
pill_radius = 0
thumb_radius = 0
shell_bw = 2
font_preset = "mono"
title_transform = "uppercase"
letter_spacing = "0.85px"
studio_title = "DUAL OBSIDIAN // LOJA"
TOML

store_ok=0
if bash ~/dotfiles/tools/pack-theme.sh /tmp/qa-store-src /tmp/qa-store-dist "http://127.0.0.1:18765" >/dev/null 2>&1; then
    python3 -m http.server 18765 --bind 127.0.0.1 --directory /tmp/qa-store-dist >/dev/null 2>&1 &
    HTTP_PID=$!
    sleep 0.6
    export SOBERANO_STORE_URL="http://127.0.0.1:18765/registry.json"

    list_out=$(~/dotfiles/scripts/soberano-theme-rs store list 2>&1 || true)
    # Open Studio directly on Store tab and capture screenshot
    store_ui_wh=$(capture_layer_tool "env SOBERANO_STORE_URL=http://127.0.0.1:18765/registry.json $HOME/dotfiles/scripts/soberano-theme-rs store" "soberano-theme-studio" "studio-loja" "$HOME/dotfiles/scripts/soberano-theme-rs" 40)
    # Install + apply via Store CLI (validates SHA-256 + tar + theme.toml + SCSS + Wayle)
    inst_ok=0
    if ~/dotfiles/scripts/soberano-theme-rs store install dual-obsidian --apply >/dev/null 2>&1; then
        sleep 1.4
        ext_active=$(cat ~/.cache/soberano_active_ext_theme.txt 2>/dev/null | tr -d '[:space:]' || true)
        if [ "$ext_active" = "dual-obsidian" ] && [ -f ~/.cache/soberano_active_theme_ui.toml ]; then
            inst_ok=1
        fi
    fi
    # Verify external theme morphs other GTK4 tools too (keybinds)
    kb_ext=$(capture_layer_tool "$HOME/dotfiles/scripts/soberano-keybinds-rs" "soberano-keybinds" "suite-keybinds-store" "$HOME/dotfiles/scripts/soberano-keybinds-rs")
    # Cleanly remove external theme and confirm fallback to built-in theme
    rm_ok=0
    if ~/dotfiles/scripts/soberano-theme-rs store remove dual-obsidian >/dev/null 2>&1; then
        if [ ! -d ~/.local/share/soberano/themes/dual-obsidian ] && [ ! -f ~/.cache/soberano_active_ext_theme.txt ]; then
            rm_ok=1
        fi
    fi
    kill "$HTTP_PID" 2>/dev/null || true
    unset SOBERANO_STORE_URL

    if printf '%s' "$list_out" | grep -q "dual-obsidian" && [ -n "$store_ui_wh" ] && [ "$inst_ok" -eq 1 ] && [ -n "$kb_ext" ] && [ "$rm_ok" -eq 1 ]; then
        store_ok=1
        printf "OK   StoreE2E | ui=%s | sha256_install=ok | ext_morph=%s | remove=ok\n" "$store_ui_wh" "$kb_ext"
    else
        printf "FAIL StoreE2E | ui=%s | inst=%s | kb_ext=%s | rm=%s\n" "${store_ui_wh:-NONE}" "$inst_ok" "${kb_ext:-NONE}" "$rm_ok"
    fi
fi
if [ "$store_ok" -ne 1 ]; then
    bad=1
fi
# Visual verification capture: Theme 3 (Velvet / Preset 1 Pilula) + Soberano Files GTK4 check
systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme.sh 3 >/dev/null 2>&1 || true
sleep 1.4
setsid -f ~/dotfiles/scripts/soberano-files-rs ~/dotfiles >/dev/null 2>&1 || true
sleep 1.8
~/dotfiles/scripts/soberano-shot-rs --output /tmp/qa-shots/files-velvet.png >/dev/null 2>&1 || true
pkill -f 'soberano-files-rs' 2>/dev/null || true
sleep 0.3
exit $bad
REMOTE_SH
) && {
    printf "%s\n" "$HUD_DASH_REPORT"
    pass "HUD Rust Cairo e Dashboard GTK4 validados ao vivo nos 5 temas novos (19..23)"
    if [ -n "$SHOTS_DIR" ]; then
        mkdir -p "$SHOTS_DIR"
        vm_ssh 'tar -C /tmp/qa-shots -cf - .' | tar -xf - -C "$SHOTS_DIR"
        pass "5 screenshots reais 1920x1080 exportados para $SHOTS_DIR"
    fi
} || {
    printf "%s\n" "$HUD_DASH_REPORT" >&2
    fail "Falha na validação de HUD/Dashboard/screenshots nos temas 19..23"
}

# Optional full site gallery capture (23 base themes with bespoke dashboard open + 13 launcher layouts + Studio tabs + Hero)
if [ -n "$GALLERY_DIR" ]; then
    GAL_REPORT=$(vm_ssh 'bash -s' <<'GAL_SH'
set -euo pipefail
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -1t "$XDG_RUNTIME_DIR/hypr" | head -n1)
export WAYLAND_DISPLAY=$(ls -1 "$XDG_RUNTIME_DIR"/wayland-* | grep -v "\.lock$" | head -n1 | xargs -r basename)
rm -rf /tmp/qa-gallery
mkdir -p /tmp/qa-gallery
bad=0

wait_layer() {
    local ns="$1" max="${2:-35}"
    for _ in $(seq 1 "$max"); do
        if hyprctl layers 2>/dev/null | grep -q "$ns"; then
            return 0
        fi
        sleep 0.12
    done
    return 1
}

wait_no_notify() {
    for _ in $(seq 1 40); do
        if ! hyprctl layers 2>/dev/null | grep -q "soberano-notify"; then
            return 0
        fi
        sleep 0.25
    done
    return 0
}

# 1) All 23 base themes with bespoke dashboard open & restored default shaders
declare -A BASE_SLUGS=(
    [1]="nordic-slate"         [2]="cyberpunk-glow"       [3]="catppuccin-velvet"
    [4]="japanese-minimalist"  [5]="everforest-mist"      [6]="crimson-eclipse"
    [7]="aurora-soundstage"    [8]="tokyo-sakura"         [9]="glassmorphism-frost"
    [10]="rog-cyber-hud"       [11]="swiss-editorial"    [12]="retro-terminal"
    [13]="archipelago-float"   [14]="macos-dock"          [15]="stealth-dark"
    [16]="blueprint-cyanotype" [17]="portal-c137"         [18]="baphomet-sigil"
    [19]="chronos-astrolabe"   [20]="radar-sonar"         [21]="origami-paper"
    [22]="synthwave-tape"      [23]="biolum-reef"
)
for t in $(seq 1 23); do
    pkill -f soberano-dashboard-rs >/dev/null 2>&1 || true
    systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme.sh "$t" >/dev/null 2>&1 || true
    sleep 2.2
    wait_no_notify
    systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-dashboard-rs >/dev/null 2>&1 &
    if wait_layer "soberano-dashboard" 30; then
        sleep 0.9
        wait_no_notify
        out="/tmp/qa-gallery/tema-${BASE_SLUGS[$t]}.png"
        if ~/dotfiles/scripts/soberano-shot-rs --output "$out" >/dev/null 2>&1 && [ -s "$out" ]; then
            printf "GAL  tema-%s ok\n" "${BASE_SLUGS[$t]}"
        else
            printf "FAIL tema-%s shot\n" "${BASE_SLUGS[$t]}" >&2
            bad=1
        fi
    else
        printf "FAIL tema-%s dash\n" "${BASE_SLUGS[$t]}" >&2
        bad=1
    fi
    ~/dotfiles/scripts/soberano-dashboard-rs >/dev/null 2>&1 || pkill -f soberano-dashboard-rs >/dev/null 2>&1 || true
    sleep 0.35
done
# Hero desktop shot: clean Biolum Reef with dashboard open (identical to active v2.7.0 look)
cp -f /tmp/qa-gallery/tema-biolum-reef.png /tmp/qa-gallery/soberano-desktop.png

# 2) All 20 structural launcher layouts across distinct themes and all 11 material options (Auto + 10 materials)
MENU_SPECS=(
    "1:spotlight:auto"
    "23:gnome-grid:glass"
    "2:start-tray:neon"
    "6:android-drawer:oled"
    "16:split-inspector:brutalist"
    "10:dock-rail:matte"
    "11:command-bar:paper"
    "3:bento-deck:glass"
    "12:terminal-deck:brutalist"
    "21:corner-pad:paper"
    "4:right-sheet:matte"
    "7:halo-search:oled"
    "19:stage-hero:neon"
    "9:category-hub:acrylic"
    "14:dual-shelf:clay"
    "8:dynamic-island:acrylic"
    "22:arcade-strip:neon"
    "20:radial-orbit:wireframe"
    "17:tactical-hud:phosphor"
    "5:bottom-strip:clay"
)
for spec in "${MENU_SPECS[@]}"; do
    IFS=':' read -r tid ly mat <<< "$spec"
    pkill -f soberano-launcher-rs >/dev/null 2>&1 || true
    systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme.sh "$tid" >/dev/null 2>&1 || true
    sleep 2.0
    wait_no_notify
    if [ "$mat" = "auto" ]; then
        systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-launcher-rs --layout "$ly" >/dev/null 2>&1 &
    else
        systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-launcher-rs --layout "$ly" --material "$mat" >/dev/null 2>&1 &
    fi
    if wait_layer "soberano-launcher" 30; then
        sleep 0.85
        wait_no_notify
        out="/tmp/qa-gallery/menu-${ly}.png"
        if ~/dotfiles/scripts/soberano-shot-rs --output "$out" >/dev/null 2>&1 && [ -s "$out" ]; then
            printf "GAL  menu-%s (theme=%s mat=%s) ok\n" "$ly" "$tid" "$mat"
        else
            printf "FAIL menu-%s shot\n" "$ly" >&2
            bad=1
        fi
    else
        printf "FAIL menu-%s layer\n" "$ly" >&2
        bad=1
    fi
    pkill -f soberano-launcher-rs >/dev/null 2>&1 || true
    sleep 0.35
done

# 3) Updated Soberano Studio shots (5 tabs including Menu · 13)
cap_studio_tab() {
    local arg="$1" name="$2" settle="${3:-1.6}"
    pkill -f soberano-theme-rs >/dev/null 2>&1 || true
    if [ -n "$arg" ]; then
        systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme-rs "$arg" >/dev/null 2>&1 &
    else
        systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme-rs >/dev/null 2>&1 &
    fi
    if wait_layer "soberano-theme-studio" 35; then
        sleep "$settle"
        wait_no_notify
        ~/dotfiles/scripts/soberano-shot-rs --output "/tmp/qa-gallery/${name}.png" >/dev/null 2>&1 || bad=1
        printf "GAL  %s ok\n" "$name"
    else
        printf "FAIL %s layer\n" "$name" >&2
        bad=1
    fi
    pkill -f soberano-theme-rs >/dev/null 2>&1 || true
    sleep 0.4
}
systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme.sh 23 >/dev/null 2>&1 || true
sleep 2.0
wait_no_notify
cap_studio_tab "" "ferramenta-temas" 2.2
cap_studio_tab "preset" "ferramenta-barras" 1.6
cap_studio_tab "menu" "ferramenta-menu" 1.6
cap_studio_tab "store" "ferramenta-loja" 3.5

systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme.sh 21 >/dev/null 2>&1 || true
sleep 2.0
wait_no_notify
cap_studio_tab "" "ferramenta-temas-origami" 2.2
exit $bad
GAL_SH
    ) && {
        mkdir -p "$GALLERY_DIR"
        vm_ssh 'tar -C /tmp/qa-gallery -cf - .' | tar -xf - -C "$GALLERY_DIR"
        printf "%s\n" "$GAL_REPORT"
        pass "Galeria completa capturada em $GALLERY_DIR ($(ls -1 "$GALLERY_DIR"/*.png | wc -l) PNGs 1920x1080)"
    } || {
        printf "%s\n" "$GAL_REPORT" >&2
        fail "Falha na captura completa da galeria (--capture-gallery)"
    }
fi

# Test live wallpaper color adaptation across the 5 new creative themes (19..23) + Theme 18
ADAPT_REPORT=$(vm_bash '
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -1t "$XDG_RUNTIME_DIR/hypr" | head -n1)
export WAYLAND_DISPLAY=$(ls -1 "$XDG_RUNTIME_DIR"/wayland-* | grep -v "\.lock$" | head -n1 | xargs -r basename)
bad=0
get_sig() {
    local gtk wayle hypr kitty fuzzel
    gtk=$(awk "/@define-color accent_color/{print \$3}" ~/.config/gtk-4.0/colors.css | tr -d ";")
    wayle=$(python3 -c "import json; d=json.load(open(\"/home/soberano/.cache/wayle/matugen-colors.json\")); print(d[\"colors\"][\"primary\"][\"dark\"][\"color\"])" 2>/dev/null || echo NONE)
    hypr=$(grep -m1 "DYNAMIC_ACTIVE_1" ~/.config/hypr/config/colors_dynamic.lua 2>/dev/null | grep -oE "[0-9a-fA-F]{6}" | head -n1 || echo NONE)
    kitty=$(grep -m1 "^cursor " ~/.config/kitty/themes/matugen.conf 2>/dev/null | awk "{print \$2}" || echo NONE)
    fuzzel=$(grep -m1 "^selection=" ~/.config/fuzzel/colors.ini 2>/dev/null | cut -d= -f2 || echo NONE)
    printf "%s|%s|%s|%s|%s" "$gtk" "$wayle" "$hypr" "$kitty" "$fuzzel"
}
for t in 18 19 20 21 22 23; do
    systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme.sh "$t" >/dev/null 2>&1 || true
    sleep 0.9
    ~/dotfiles/scripts/WallpaperSelect.sh --apply ~/dotfiles/wallpapers/Portal-C137-Lab.webp >/dev/null 2>&1
    sleep 0.8
    sig_a=$(get_sig)
    ~/dotfiles/scripts/WallpaperSelect.sh --apply ~/dotfiles/wallpapers/Red_Eclipse.webp >/dev/null 2>&1
    sleep 0.8
    sig_b=$(get_sig)
    sh_chk="ok"
    [ -f ~/.cache/soberano_active_shader.frag ] || sh_chk="MISSING_ADAPTIVE_SHADER"
    if [ "$sig_a" != "$sig_b" ] && ! echo "$sig_a $sig_b" | grep -q "NONE" && [ "$sh_chk" = "ok" ]; then
        printf "OK   Theme %2d adapt: green=[%s] -> red=[%s] | shader=%s\n" "$t" "$sig_a" "$sig_b" "$sh_chk"
    else
        printf "FAIL Theme %2d adapt: green=[%s] -> red=[%s] | shader=%s\n" "$t" "$sig_a" "$sig_b" "$sh_chk"
        bad=1
    fi
done
exit $bad
' 2>&1) && {
    printf "%s\n" "$ADAPT_REPORT"
    pass "Adaptação dinâmica de cores ao trocar papel de parede validada (GTK4, Wayle, Hyprland, Kitty, Fuzzel)"
} || {
    printf "%s\n" "$ADAPT_REPORT" >&2
    fail "Falha na adaptação de cores ao trocar papel de parede"
}

# Verify consolidated Rust tools live in session:
# 1) soberano-power-rs + hardened helper WITHOUT NOPASSWD:ALL (real vm.swappiness toggle + Wayle stop/start + 0 stuck sudo)
# 2) shader-manager.sh wrapper -> soberano-theme-rs shader (toggle / status / refresh)
# 3) wallpaper-picker-rs CLI (--live-status / --restore)
# 4) soberano-sounds-gen-rs (parallel Opus synthesis check)
TOOLS_REPORT=$(vm_bash '
set -euo pipefail
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -1t "$XDG_RUNTIME_DIR/hypr" | head -n1)
export WAYLAND_DISPLAY=$(ls -1 "$XDG_RUNTIME_DIR"/wayland-* | grep -v "\.lock$" | head -n1 | xargs -r basename)

# Revoke ALL generic NOPASSWD rules in this disposable VM so ONLY /etc/sudoers.d/50-soberano-power remains passwordless!
# Keep authenticated %wheel ALL=(ALL:ALL) ALL so sudo -n stays strictly DENIED while passworded sudo -S works for S4 setup QA.
sudo bash -c '\''
for f in /etc/sudoers.d/*; do
    [ -f "$f" ] || continue
    [ "$(basename "$f")" = "50-soberano-power" ] && continue
    rm -f "$f"
done
sed -i "/NOPASSWD/s/^/# /" /etc/sudoers
printf "%%wheel ALL=(ALL:ALL) ALL\n" > /etc/sudoers.d/10-qa-wheel-passwd
chmod 0440 /etc/sudoers.d/10-qa-wheel-passwd
'\''
sudo -k

# Confirm generic sudo -n is now DENIED (proves no NOPASSWD:ALL bypass!)
generic_sudo_rc=0
sudo -n true >/dev/null 2>&1 || generic_sudo_rc=$?

# Confirm helper rejects unauthorized arguments at sudoers layer
bad_rc=0
sudo -n /usr/local/libexec/soberano-power-helper --apply-hw bogus >/dev/null 2>&1 || bad_rc=$?

# 1. GameMode ON via wrapper -> soberano-power-rs -> hardened helper
~/dotfiles/scripts/GameMode.sh
sleep 1.0
gm_on_state=$(cat "$XDG_RUNTIME_DIR/hypr_gamemode.state" 2>/dev/null || true)
gm_on_swap=$(cat /proc/sys/vm/swappiness)
gm_on_wayle=$(systemctl --user is-active soberano-bar.service 2>/dev/null || true)
gm_on_stuck=$(pgrep -c sudo 2>/dev/null || true)
gm_on_stuck="${gm_on_stuck:-0}"

# 2. GameMode OFF -> restores Soberano Bar + vm.swappiness=60
~/dotfiles/scripts/GameMode.sh
sleep 1.5
gm_off_swap=$(cat /proc/sys/vm/swappiness)
gm_off_wayle=$(systemctl --user is-active soberano-bar.service 2>/dev/null || true)
gm_off_stuck=$(pgrep -c sudo 2>/dev/null || true)
gm_off_stuck="${gm_off_stuck:-0}"

# 3. Shader manager wrapper -> soberano-theme-rs shader
~/dotfiles/config/hypr/scripts/shader-manager.sh vibrance
sh_v=$(~/dotfiles/scripts/soberano-theme-rs shader status)
~/dotfiles/config/hypr/scripts/shader-manager.sh toggle
sh_off=$(~/dotfiles/scripts/soberano-theme-rs shader status)
~/dotfiles/config/hypr/scripts/shader-manager.sh toggle
sh_back=$(~/dotfiles/scripts/soberano-theme-rs shader status)

# 4. Live wallpaper status + sound gen single-theme smoke test
lw_st=$(~/dotfiles/scripts/soberano-livewallpaper.sh --status)
rm -rf /tmp/qa-snd-test
~/dotfiles/scripts/soberano-sounds-gen.sh --out /tmp/qa-snd-test --theme cyberpunk-glow --force >/dev/null
snd_cnt=$(ls -1 /tmp/qa-snd-test/cyberpunk-glow/*.opus 2>/dev/null | wc -l)
rm -rf /tmp/qa-snd-test

# 5. Verify event-driven soberano-soundd-rs (.socket2.sock) & Cairo-GSK HUD (0 GPU FDs)
snd_log_ok=0
if grep -q "event-push conectado" "$XDG_RUNTIME_DIR/soberano-sound/daemon.log" 2>/dev/null; then
    snd_log_ok=1
fi
ipc_bench=$(~/dotfiles/scripts/soberano-soundd-rs --bench-ipc 10 2>/dev/null || echo "FAIL")
snd_ctl_ok=0
if ~/dotfiles/scripts/soberano-sound-ctl.sh status 2>/dev/null | grep -q "daemon.*ativo"; then
    snd_ctl_ok=1
fi
scheme_ok=0
if ~/dotfiles/scripts/MatugenSchemeSelect.sh vibrant >/dev/null 2>&1 \
    && grep -q "vibrant" ~/.config/wayle/config.toml 2>/dev/null; then
    scheme_ok=1
fi
anim_ok=0
if ~/dotfiles/scripts/HyprAnimationsSelector.sh "2. Smooth-Fluid" >/dev/null 2>&1 \
    && cmp -s ~/.config/hypr/config/animations.lua ~/dotfiles/config/hypr/animations/"2. Smooth-Fluid.lua"; then
    anim_ok=1
fi
kill_cli_ok=0
if ~/dotfiles/scripts/soberano-power-rs --help 2>/dev/null | grep -q -- "--kill-active"; then
    kill_cli_ok=1
fi
hud_restore_ok=0
if ~/dotfiles/scripts/soberano-theme-rs restore-hud >/dev/null 2>&1; then
    sleep 0.6
    if pgrep -f "soberano-theme-hud-rs --hud" >/dev/null 2>&1; then
        hud_restore_ok=1
    fi
fi
awww_z=$(ps -eo stat=,comm= 2>/dev/null | grep -cE "^Z.*awww" || true)
if [ "$awww_z" != "0" ]; then
    ps -eo pid,ppid,stat,comm,args 2>/dev/null | grep -E "awww|wayle" >&2 || true
    journalctl --user -u awww-daemon.service -u wayle.service --no-pager -n 20 >&2 || true
fi
hud_gpu_fds=0
hud_pid=$(pgrep -f "soberano-theme-hud-rs --hud" | head -n1 || true)
if [ -n "$hud_pid" ]; then
    hud_gpu_fds=$(ls -l "/proc/$hud_pid/fd" 2>/dev/null | grep -icE "nvidia|dri/render|dma_buf" || true)
fi
bar_gpu_fds=99
bar_pss_kb=999999
bar_pid=$(pgrep -f "(^|/)soberano-bar-rs([[:space:]]|$)" | head -n1 || true)
if [ -n "$bar_pid" ]; then
    bar_gpu_fds=$(ls -l "/proc/$bar_pid/fd" 2>/dev/null | grep -icE "nvidia|dri/render|dma_buf" || true)
    bar_pss_kb=$(awk "/^Pss:/{print \$2; exit}" "/proc/$bar_pid/smaps_rollup" 2>/dev/null || echo 999999)
    if [ "${bar_pss_kb:-999999}" -ge 25600 ]; then
        awk "/^[0-9a-f]+-[0-9a-f]+/{m=(\$6!=\"\"?\$6:\"[anon]\")} /^Pss:/{a[m]+=\$2} END{for(k in a) if(a[k]>=256) printf \"BAR_SMAPS %6d KB %s\\n\", a[k], k}" "/proc/$bar_pid/smaps" 2>/dev/null | sort -rn | head -n 12 >&2 || true
    fi
fi
bar_osd_ok=0
if ~/dotfiles/scripts/soberano-bar-rs osd volume 77 >/dev/null 2>&1; then
    sleep 0.25
    hyprctl layers 2>/dev/null | grep -q "soberano-osd" && bar_osd_ok=1
fi
bar_notif_ok=0
if notify-send -t 1500 -a "QA" "Soberano Bar" "Toast OK" >/dev/null 2>&1; then
    sleep 0.3
    hyprctl layers 2>/dev/null | grep -q "soberano-notify" && bar_notif_ok=1
fi
soundd_svc_ok=0
if systemctl --user is-active --quiet soberano-soundd.service 2>/dev/null; then
    soundd_svc_ok=1
fi
audiod_svc_ok=0
audiod_err22=$(journalctl --user -u soberano-audiod.service --no-pager 2>/dev/null | grep -ci "start node error -22" || true)
audiod_json=$(~/dotfiles/scripts/soberano-audiod status --json 2>/dev/null || true)
audiod_active=$(systemctl --user is-active soberano-audiod.service 2>/dev/null || echo inactive)
audiod_deg=$(printf "%s" "$audiod_json" | grep -oE "\"degraded\"[[:space:]]*:[[:space:]]*(true|false)" | head -n1 | awk -F: "{gsub(/[[:space:]]/,\"\",\$2); print \$2}" || echo none)
audiod_conf=0
[ -f ~/.config/pipewire/pipewire.conf.d/50-soberano-lowlatency.conf ] && audiod_conf=1
if [ "$audiod_active" = "active" ] \
    && [ "$audiod_err22" = "0" ] \
    && [ "$audiod_conf" = "1" ] \
    && [ "$audiod_deg" = "false" ]; then
    audiod_svc_ok=1
else
    printf "AUDIOD_DIAG active=%s conf=%s deg=%s e22=%s\n" "$audiod_active" "$audiod_conf" "$audiod_deg" "$audiod_err22" >&2
fi
doctor_live_ok=0
if ~/dotfiles/scripts/soberano-doctor.sh --quiet >/dev/null 2>&1; then
    doctor_live_ok=1
fi
lock_chk_ok=0
if ~/dotfiles/scripts/soberano-lock-rs --check >/dev/null 2>&1; then
    lock_chk_ok=1
fi
legacy_clean_ok=0
if [ -z "$(~/dotfiles/scripts/soberano-cleanup-legacy.sh --list 2>/dev/null || echo ERR)" ]; then
    legacy_clean_ok=1
fi

# 6. Verify autoupdate TimeoutStartSec >= 900, GTK3/GTK4 dark + Matugen import, and Nemo MIME default
au_timeout=$(grep -m1 "^TimeoutStartSec=" ~/.config/systemd/user/soberano-autoupdate.service 2>/dev/null | cut -d= -f2 || echo 0)
gtk_ok=0
if grep -q "colors\.css" ~/.config/gtk-3.0/gtk.css 2>/dev/null \
    && grep -q "colors\.css" ~/.config/gtk-4.0/gtk.css 2>/dev/null \
    && grep -q "theme_bg_color" ~/.config/gtk-3.0/colors.css 2>/dev/null \
    && grep -q "gtk-application-prefer-dark-theme=1" ~/.config/gtk-3.0/settings.ini 2>/dev/null \
    && grep -q "adw-gtk3-dark" ~/.config/gtk-3.0/settings.ini 2>/dev/null; then
    gtk_ok=1
fi
dir_mime=$(xdg-mime query default inode/directory 2>/dev/null || echo NONE)

printf "SUDO_DENIED=%s REJECT_RC=%s GM_ON(state=%s swap=%s bar=%s stuck=%s) GM_OFF(swap=%s bar=%s stuck=%s) BAR(pss_kb=%s gpu_fds=%s osd=%s notif=%s) SHADER(%s->%s->%s) LIVE=%s SND=%s SOUNDD_EVT=%s SOUNDD_SVC=%s AUDIOD_SVC=%s(e22=%s) DOCTOR_LIVE=%s LOCK_CHK=%s LEGACY_CLEAN=%s SND_CTL=%s SCHEME=%s ANIM=%s KILL_CLI=%s HUD_RESTORE=%s AWWW_Z=%s HUD_GPU_FDS=%s AU_TO=%s GTK_DARK=%s MIME=%s IPC=(%s)\n" \
    "$generic_sudo_rc" "$bad_rc" \
    "$gm_on_state" "$gm_on_swap" "$gm_on_wayle" "$gm_on_stuck" \
    "$gm_off_swap" "$gm_off_wayle" "$gm_off_stuck" \
    "$bar_pss_kb" "$bar_gpu_fds" "$bar_osd_ok" "$bar_notif_ok" \
    "$sh_v" "$sh_off" "$sh_back" "$lw_st" "$snd_cnt" "$snd_log_ok" "$soundd_svc_ok" "$audiod_svc_ok" "$audiod_err22" "$doctor_live_ok" "$lock_chk_ok" "$legacy_clean_ok" "$snd_ctl_ok" "$scheme_ok" "$anim_ok" "$kill_cli_ok" "$hud_restore_ok" "$awww_z" "$hud_gpu_fds" "$au_timeout" "$gtk_ok" "$dir_mime" "$ipc_bench"

[ "$generic_sudo_rc" -ne 0 ] && [ "$bad_rc" -ne 0 ] \
    && [ "$gm_on_state" = "1" ] && [ "$gm_on_swap" = "10" ] && [ "$gm_on_wayle" != "active" ] && [ "$gm_on_stuck" = "0" ] \
    && [ "$gm_off_swap" = "60" ] && [ "$gm_off_wayle" = "active" ] && [ "$gm_off_stuck" = "0" ] \
    && [ "$bar_gpu_fds" = "0" ] && [ "${bar_pss_kb:-999999}" -lt 25600 ] && [ "$bar_osd_ok" = "1" ] && [ "$bar_notif_ok" = "1" ] \
    && [ "$sh_v" = "vibrance" ] && [ "$sh_off" = "off" ] && [ "$sh_back" = "vibrance" ] \
    && [ "$lw_st" = "inactive" ] && [ "$snd_cnt" -ge 11 ] \
    && [ "$snd_log_ok" = "1" ] && [ "$soundd_svc_ok" = "1" ] && [ "$audiod_svc_ok" = "1" ] && [ "$doctor_live_ok" = "1" ] && [ "$lock_chk_ok" = "1" ] && [ "$legacy_clean_ok" = "1" ] && [ "$snd_ctl_ok" = "1" ] && [ "$scheme_ok" = "1" ] && [ "$anim_ok" = "1" ] && [ "$kill_cli_ok" = "1" ] && [ "$hud_restore_ok" = "1" ] && [ "$awww_z" = "0" ] && [ "$hud_gpu_fds" = "0" ] \
    && [ "${au_timeout:-0}" -ge 900 ] && [ "$gtk_ok" = "1" ] && [ "$dir_mime" = "soberano-files.desktop" ] \
    && echo "$ipc_bench" | grep -q "mediana"
' 2>&1) && {
    printf "%s\n" "$TOOLS_REPORT"
    pass "Rust power-helper (sem NOPASSWD:ALL), GameMode, shader-manager, livewallpaper e sounds-gen-rs validados ao vivo"
} || {
    printf "%s\n" "$TOOLS_REPORT" >&2
    fail "Falha na validação ao vivo de power-helper / GameMode / shader / sounds-gen-rs"
}

# Verify opt-in Autonomous System Updater (soberano-sysup-helper) end-to-end with NOPASSWD:ALL already revoked:
#   1) opt-in off by default + desktop entry present
#   2) --install-auto-helper creates root:root 0755 helper + wildcard-free visudo sudoers + active timer
#   3) sudo -n rejects unauthorized flags while whitelisted --helper-sync-schedule succeeds passwordless
#   4) GameMode=1 triggers deferred_gaming guard; normal --helper-run-auto completes cleanly (status=ok)
#   5) --uninstall-auto-helper revokes and removes every artifact cleanly
AUTO_REPORT=$(vm_bash '
set -euo pipefail
desktop_ok=0
[ -f ~/.local/share/applications/soberano-sysup.desktop ] && desktop_ok=1
default_off=0
if [ ! -e /usr/local/libexec/soberano-sysup-helper ] && [ ! -e /etc/sudoers.d/50-soberano-sysup ]; then
    default_off=1
fi

echo soberano | sudo -S -k /home/soberano/dotfiles/scripts/soberano-sysup-rs \
    --install-auto-helper --user soberano --mode fast --schedule daily --time 04:00 >/dev/null

perm=$(stat -c "%u:%g:%a" /usr/local/libexec/soberano-sysup-helper 2>/dev/null || echo BAD)
visudo_ok=0
if echo soberano | sudo -S visudo -cf /etc/sudoers.d/50-soberano-sysup >/dev/null 2>&1 \
    && ! echo soberano | sudo -S grep -q "\*" /etc/sudoers.d/50-soberano-sysup; then
    visudo_ok=1
fi
timer_ok=0
if systemctl is-enabled --quiet soberano-sysup-auto.timer && systemctl is-active --quiet soberano-sysup-auto.timer; then
    timer_ok=1
fi
# Pause timer after verifying activation so Persistent=true + OnBootSec=5min does not race our direct --helper-run-auto assertions
echo soberano | sudo -S systemctl stop soberano-sysup-auto.timer >/dev/null 2>&1 || true
for _ in $(seq 1 60); do
    systemctl is-active --quiet soberano-sysup-auto.service 2>/dev/null || break
    sleep 1
done

# Clear sudo timestamp so sudo -n tests strictly our hardened sudoers rule
sudo -k
unauth_rc=0
sudo -n /usr/local/libexec/soberano-sysup-helper --uninstall-auto-helper >/dev/null 2>&1 || unauth_rc=$?
sync_rc=0
sudo -n /usr/local/libexec/soberano-sysup-helper --helper-sync-schedule >/dev/null 2>&1 || sync_rc=$?
status_user_ok=0
if /home/soberano/dotfiles/scripts/soberano-sysup-rs --auto-status 2>/dev/null | grep -q "estado       : ATIVO"; then
    status_user_ok=1
fi

# Gaming deferral guard test
echo 1 > /tmp/soberano_gamemode.state
echo soberano | sudo -S /usr/local/libexec/soberano-sysup-helper --helper-run-auto >/dev/null
defer_st=$(grep -m1 "^LAST_RUN_STATUS=" /var/lib/soberano-sysup/last-run.env 2>/dev/null | cut -d= -f2 | tr -d "\"" || echo MISS)
rm -f /tmp/soberano_gamemode.state

# Real autonomous legacy + strict orphan retirement E2E (with NOPASSWD:ALL already revoked):
# Install tiny official legacy package replaced by soberano-launcher-rs (fuzzel) + tiny strict orphan (dos2unix --asdeps),
# verify decline ("n") keeps fuzzel, then confirm headless --helper-run-auto retires fuzzel and cleans dos2unix cleanly.
echo soberano | sudo -S pacman -S --needed --noconfirm fuzzel >/dev/null
echo soberano | sudo -S pacman -S --needed --asdeps --noconfirm dos2unix >/dev/null
leg_list=$(/home/soberano/dotfiles/scripts/soberano-cleanup-legacy.sh --list 2>/dev/null | sort | paste -sd, - || true)
printf "n\n" | /home/soberano/dotfiles/scripts/soberano-cleanup-legacy.sh --only all >/dev/null 2>&1 || true
leg_keep_ok=0
if pacman -Qq fuzzel >/dev/null 2>&1; then
    leg_keep_ok=1
fi

# Real headless autonomous run (pacman -Syu + soberano-update --background + auto legacy & strict orphan cleanup)
echo soberano | sudo -S /usr/local/libexec/soberano-sysup-helper --helper-run-auto >/dev/null
run_st=$(grep -m1 "^LAST_RUN_STATUS=" /var/lib/soberano-sysup/last-run.env 2>/dev/null | cut -d= -f2 | tr -d "\"" || echo MISS)
leg_auto_env=$(grep -m1 "^LEGACY_REMOVED=" /var/lib/soberano-sysup/last-run.env 2>/dev/null | cut -d= -f2 | tr -d "\"" || echo "")
leg_auto_ok=0
if ! pacman -Qq fuzzel >/dev/null 2>&1 && printf "%s" "$leg_auto_env" | grep -qw "fuzzel"; then
    leg_auto_ok=1
fi
orph_auto_env=$(grep -m1 "^ORPHANS_REMOVED=" /var/lib/soberano-sysup/last-run.env 2>/dev/null | cut -d= -f2 | tr -d "\"" || echo "")
orph_auto_ok=0
if ! pacman -Qq dos2unix >/dev/null 2>&1 && printf "%s" "$orph_auto_env" | grep -qw "dos2unix"; then
    orph_auto_ok=1
fi
log_ok=0
[ -s /var/log/soberano-sysup-auto.log ] && log_ok=1

# Full revocation test
echo soberano | sudo -S /home/soberano/dotfiles/scripts/soberano-sysup-rs --uninstall-auto-helper >/dev/null
revoked_ok=0
if [ ! -e /usr/local/libexec/soberano-sysup-helper ] \
    && [ ! -e /etc/sudoers.d/50-soberano-sysup ] \
    && [ ! -e /etc/systemd/system/soberano-sysup-auto.timer ] \
    && [ ! -e /etc/systemd/system/soberano-sysup-auto.service ] \
    && [ ! -e /etc/soberano/sysup-auto.conf ]; then
    revoked_ok=1
fi

printf "DESKTOP=%s DEFAULT_OFF=%s PERM=%s VISUDO=%s TIMER=%s UNAUTH_RC=%s SYNC_RC=%s STATUS_USER=%s DEFER=%s LEG_LIST=%s LEG_KEEP=%s LEG_AUTO=%s(%s) ORPH_AUTO=%s(%s) RUN=%s LOG=%s REVOKED=%s\n" \
    "$desktop_ok" "$default_off" "$perm" "$visudo_ok" "$timer_ok" "$unauth_rc" "$sync_rc" "$status_user_ok" "$defer_st" "$leg_list" "$leg_keep_ok" "$leg_auto_ok" "$leg_auto_env" "$orph_auto_ok" "$orph_auto_env" "$run_st" "$log_ok" "$revoked_ok"

[ "$desktop_ok" = "1" ] && [ "$default_off" = "1" ] && [ "$perm" = "0:0:755" ] \
    && [ "$visudo_ok" = "1" ] && [ "$timer_ok" = "1" ] \
    && [ "$unauth_rc" -ne 0 ] && [ "$sync_rc" = "0" ] && [ "$status_user_ok" = "1" ] \
    && [ "$defer_st" = "deferred_gaming" ] && [ "$leg_list" = "fuzzel" ] \
    && [ "$leg_keep_ok" = "1" ] && [ "$leg_auto_ok" = "1" ] && [ "$orph_auto_ok" = "1" ] \
    && [ "$run_st" = "ok" ] && [ "$log_ok" = "1" ] && [ "$revoked_ok" = "1" ]
' 2>&1) && {
    printf "%s\n" "$AUTO_REPORT"
    pass "Modo Autônomo SysUp + aposentadoria de legados + limpeza de órfãos estritos validados ponta-a-ponta"
} || {
    printf "%s\n" "$AUTO_REPORT" >&2
    fail "Falha na validação ponta-a-ponta do Modo Autônomo SysUp / legados / órfãos"
}

# Verify real S4 hibernation end-to-end inside disposable KVM VM (open DRM + Btrfs/GRUB):
# Note TOOLS_REPORT revoked generic NOPASSWD above, so we invoke --hibernate-setup as root only inside VM
# via QEMU guest reboot check + real S4 power-off and resume retaining RAM boot_id and tmpfs state.
HIB_REPORT=""
hib_ok=0
if vm_bash 'test -r /sys/power/state && grep -qw disk /sys/power/state'; then
    if HIB_DRY_OUT=$(vm_bash '/home/soberano/dotfiles/scripts/soberano-power-rs --hibernate-setup --dry-run 2>&1') \
        && HIB_SETUP_OUT=$(vm_bash 'echo soberano | sudo -S -k /home/soberano/dotfiles/scripts/soberano-power-rs --hibernate-setup 2>&1'); then
        BOOT_ID_BEFORE=$(vm_bash 'cat /proc/sys/kernel/random/boot_id')
        vm_bash 'setsid bash -c "sleep 1; echo soberano | sudo -S systemctl reboot" </dev/null >/dev/null 2>&1 &' || true
        sleep 5
        if wait_qa_ssh 60; then
            STATUS_OUT=$(vm_bash '~/dotfiles/scripts/soberano-power-rs --hibernate-status 2>&1 || true')
            BOOT_ID_PRE_S4=$(vm_bash 'echo ok > /dev/shm/qa-hib-marker && cat /proc/sys/kernel/random/boot_id')
            if [ "$BOOT_ID_PRE_S4" != "$BOOT_ID_BEFORE" ] \
                && echo "$STATUS_OUT" | grep -q "estado           : PRONTO" \
                && echo "$STATUS_OUT" | grep -q "AMD/Intel (suporte DRM nativo)"; then
                QPID=$(cat "$TMP_VM/qemu.pid" 2>/dev/null || true)
                vm_bash 'setsid bash -c "sleep 1; echo soberano | sudo -S systemctl hibernate >/tmp/qa-hib-cmd.log 2>&1" </dev/null >/dev/null 2>&1 &' || true
                pw_off=0
                if [ -n "$QPID" ]; then
                    for _ in $(seq 1 60); do
                        if ! kill -0 "$QPID" 2>/dev/null; then
                            pw_off=1
                            break
                        fi
                        sleep 1
                    done
                fi
                if [ "$pw_off" -eq 1 ]; then
                    sleep 0.5
                    start_qa_vm
                    if wait_qa_ssh 60; then
                        RESUMED_CHECK=$(vm_bash 'printf "%s|%s|%s\n" "$(cat /proc/sys/kernel/random/boot_id)" "$(cat /dev/shm/qa-hib-marker 2>/dev/null || echo MISS)" "$(journalctl -b --no-pager -g "Waking up from system sleep state S4" -q 2>/dev/null | tail -n1)"')
                        BOOT_ID_AFTER="${RESUMED_CHECK%%|*}"
                        REST="${RESUMED_CHECK#*|}"
                        MARKER_VAL="${REST%%|*}"
                        S4_LOG="${REST#*|}"
                        HIB_REPORT="HIB_DRM_BTRFS(setup=ok boot_before=$BOOT_ID_BEFORE pre_s4=$BOOT_ID_PRE_S4 after=$BOOT_ID_AFTER marker=$MARKER_VAL)"
                        if [ "$BOOT_ID_AFTER" = "$BOOT_ID_PRE_S4" ] && [ "$MARKER_VAL" = "ok" ] && [ -n "$S4_LOG" ]; then
                            hib_ok=1
                        fi
                    else
                        HIB_REPORT="Timeout SSH após retomar VM do estado S4"
                    fi
                else
                    GUEST_DIAG=$(vm_bash 'echo "CMD_LOG:"; cat /tmp/qa-hib-cmd.log 2>/dev/null || true; echo "SWAP:"; swapon --show 2>/dev/null || true; free -m 2>/dev/null || true; echo "INHIBIT:"; systemd-inhibit --list --no-pager 2>/dev/null || true; echo "JOURNAL:"; journalctl -b -u systemd-hibernate.service -u systemd-logind.service --no-pager -n 15 2>/dev/null || true' 2>/dev/null || echo "(guest SSH unreachable)")
                    HIB_REPORT="QEMU não desligou em ACPI S4 dentro de 60s (tmp_df: $(df -h "$TMP_VM" | tail -n1); qemu_log: $(tail -n 5 "$TMP_VM/qemu.log" 2>/dev/null | tr '\n' ' '))\n$GUEST_DIAG"
                fi
            else
                HIB_REPORT="--hibernate-status pós-reboot inválido (before=$BOOT_ID_BEFORE pre=$BOOT_ID_PRE_S4): $STATUS_OUT"
            fi
        else
            HIB_REPORT="Timeout aguardando SSH após reboot pós-hibernate-setup"
        fi
    else
        HIB_REPORT="Falha em --hibernate-setup na VM: dry=$HIB_DRY_OUT setup=$HIB_SETUP_OUT"
    fi
fi
if [ "$hib_ok" -eq 1 ]; then
    printf "%s\n" "$HIB_REPORT"
    pass "Hibernação S4 real validada na VM [${DISTRO_TARGET^^}] (DRM aberto + Btrfs swapfile + GRUB + retomada RAM)"
else
    printf "%s\n" "$HIB_REPORT" >&2
    fail "Falha na validação S4 ponta-a-ponta na VM [${DISTRO_TARGET^^}]"
fi

# Verify Soberano Steam opt-in persistence (Option A) and Nehalem portability (`--scan` / `--help`)
STEAM_QA_OUT=""
if STEAM_QA_OUT=$(vm_bash '
set -euo pipefail
rm -f ~/.config/soberano/features.conf ~/.local/share/applications/soberano-steam.desktop ~/.local/bin/soberano-steam ~/.local/bin/soberano-steam-rs
SOBERANO_NONINTERACTIVE=1 bash ~/dotfiles/scripts/soberano-steam-feature.sh prompt-once
st_off="$(bash ~/dotfiles/scripts/soberano-steam-feature.sh status || true)"
[ "$st_off" = "disabled" ]
[ ! -e ~/.local/share/applications/soberano-steam.desktop ]
SOBERANO_NONINTERACTIVE=1 bash ~/dotfiles/scripts/soberano-steam-feature.sh prompt-once
st_off2="$(bash ~/dotfiles/scripts/soberano-steam-feature.sh status || true)"
[ "$st_off2" = "disabled" ]
bash ~/dotfiles/scripts/soberano-steam-feature.sh enable
[ -f ~/.local/share/applications/soberano-steam.desktop ]
[ -L ~/.local/bin/soberano-steam ]
~/dotfiles/scripts/soberano-steam-rs --scan >/dev/null
bash ~/dotfiles/scripts/soberano-steam-feature.sh disable
[ ! -e ~/.local/share/applications/soberano-steam.desktop ]
echo "STEAM_OPTIN_AND_SCAN_OK (off=$st_off repeat=$st_off2)"
' 2>&1); then
    printf "%s\n" "$STEAM_QA_OUT"
    pass "Soberano Steam opt-in persistente (Opção A) e binário portável (--scan) validados na VM"
else
    printf "%s\n" "$STEAM_QA_OUT" >&2
    fail "Falha na validação do Soberano Steam / opt-in na VM"
fi

# Verify Soberano EAC Sandbox strict opt-in (default disabled, never re-prompts, Nehalem --check)
EAC_QA_OUT=""
if EAC_QA_OUT=$(vm_bash '
set -euo pipefail
rm -f ~/.local/share/applications/soberano-eac-sandbox.desktop ~/.local/bin/soberano-eac-sandbox ~/.local/bin/soberano-eac-helper
if [ -f ~/.config/soberano/features.conf ]; then
    grep -v "^SOBERANO_EAC_SANDBOX=" ~/.config/soberano/features.conf > /tmp/feat.tmp || true
    mv -f /tmp/feat.tmp ~/.config/soberano/features.conf
fi
SOBERANO_NONINTERACTIVE=1 bash ~/dotfiles/scripts/soberano-eac-feature.sh prompt-once
st_off="$(bash ~/dotfiles/scripts/soberano-eac-feature.sh status || true)"
[ "$st_off" = "disabled" ]
[ ! -e ~/.local/share/applications/soberano-eac-sandbox.desktop ]
[ ! -e ~/.local/bin/soberano-eac-sandbox ]
SOBERANO_NONINTERACTIVE=1 bash ~/dotfiles/scripts/soberano-eac-feature.sh prompt-once
st_off2="$(bash ~/dotfiles/scripts/soberano-eac-feature.sh status || true)"
[ "$st_off2" = "disabled" ]
bash ~/dotfiles/scripts/soberano-eac-feature.sh enable
[ -f ~/.local/share/applications/soberano-eac-sandbox.desktop ]
[ -L ~/.local/bin/soberano-eac-sandbox ]
~/dotfiles/scripts/soberano-eac-sandbox --check >/dev/null
~/dotfiles/scripts/soberano-eac-helper --help >/dev/null
bash ~/dotfiles/scripts/soberano-eac-feature.sh disable
[ ! -e ~/.local/share/applications/soberano-eac-sandbox.desktop ]
[ ! -e ~/.local/bin/soberano-eac-sandbox ]
echo "EAC_OPTIN_AND_CHECK_OK (off=$st_off repeat=$st_off2)"
' 2>&1); then
    printf "%s\n" "$EAC_QA_OUT"
    pass "Soberano EAC Sandbox opt-in estrito (default disabled) e binários portáteis validados na VM"
else
    printf "%s\n" "$EAC_QA_OUT" >&2
    fail "Falha na validação do Soberano EAC Sandbox opt-in na VM"
fi

step "Resumo Final do QA"
printf "PASS: %d | FAIL: %d\n" "$PASS_CNT" "$FAIL_CNT"
[ "$FAIL_CNT" -eq 0 ]
