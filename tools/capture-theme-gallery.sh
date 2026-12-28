#!/usr/bin/env bash
# ==============================================================================
# Soberano — Full Theme & Tool Layout Gallery Capture (Disposable Arch KVM VM)
#
# Captures dark-mode screenshots inside a disposable KVM overlay on port 2224
# (never touching port 2222 or base images):
#   - 48 system themes (23 built-in + 25 Store) x all shipped tools/screens
#   - 120 Ferramentas Soberanas layouts (12 tools x 10 layouts each)
#
# Outputs PNGs to OUT_DIR/themes/<slug>/<tool>.png and
# OUT_DIR/layouts/<tool>/<layout>.png, then (on host) converts to 1280x720 WebP
# and builds manifest.json when --webp-dir is specified.
#
# Usage:
#   tools/capture-theme-gallery.sh [OPTIONS]
#
# Options:
#   --out DIR          Output directory for raw PNGs (default: /var/tmp/soberano-theme-gallery)
#   --webp-dir DIR     Also export 1280x720 WebP + manifest.json to DIR
#   --repo PATH        Dotfiles repo path (default: parent of this script)
#   --store PATH       soberano-themes repo path
#   --base-qcow PATH   Base Arch qcow2 image (default: ~/VMs/soberano-test/base-arch.qcow2)
#   --port PORT        SSH port for disposable VM (default: 2224; refuses 2222)
#   --themes LIST      Comma-separated theme slugs to capture (default: all 48)
#   --tools LIST       Comma-separated tool slugs to capture (default: all)
#   --layout-tools L   Comma-separated tool slugs for 10-layout showcase (default: all 12)
#   --layout-theme S   Theme slug used when capturing the 120 layouts (default: biolum-reef)
#   --only-layouts     Skip the 48-theme matrix; capture only layouts
#   --no-layouts       Skip the 120-layout showcase
#   --skip-existing    Resume cleanly by skipping already-existing non-empty PNGs
#   --skip-setup       Reuse an already-booted VM on --port (skips boot/install/store stage)
#   --keep-vm          Do not kill/delete the disposable VM overlay on exit
#   --vm-dir DIR       Directory for overlay VM state (default: mktemp under /var/tmp)
#   --webp-quality Q   WebP quality 1..100 (default: 74)
#   --convert-only     Skip VM entirely; only convert existing PNGs in --out to --webp-dir
#   -h, --help         Show this help
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
STORE_DIR="${HOME}/WORKSPACE_CORE/2_Projetos_e_Bots/soberano-themes"
BASE_QCOW="${HOME}/VMs/soberano-test/base-arch.qcow2"
SSH_PORT="2224"
OUT_DIR="/var/tmp/soberano-theme-gallery"
WEBP_DIR=""
WEBP_QUALITY="74"
THEMES_FILTER=""
TOOLS_FILTER=""
LAYOUT_TOOLS_FILTER=""
LAYOUT_THEME="biolum-reef"
ONLY_LAYOUTS=false
NO_LAYOUTS=false
SKIP_EXISTING=false
SKIP_SETUP=false
KEEP_VM=false
VM_DIR=""
CONVERT_ONLY=false

while [ $# -gt 0 ]; do
    case "$1" in
        --out)            OUT_DIR="$2"; shift 2 ;;
        --webp-dir)       WEBP_DIR="$2"; shift 2 ;;
        --repo)           REPO_DIR="$(readlink -f "$2")"; shift 2 ;;
        --store)          STORE_DIR="$(readlink -f "$2")"; shift 2 ;;
        --base-qcow)      BASE_QCOW="$2"; shift 2 ;;
        --port)           SSH_PORT="$2"; shift 2 ;;
        --themes)         THEMES_FILTER="$2"; shift 2 ;;
        --tools)          TOOLS_FILTER="$2"; shift 2 ;;
        --layout-tools)   LAYOUT_TOOLS_FILTER="$2"; shift 2 ;;
        --layout-theme)   LAYOUT_THEME="$2"; shift 2 ;;
        --only-layouts)   ONLY_LAYOUTS=true; shift ;;
        --no-layouts)     NO_LAYOUTS=true; shift ;;
        --skip-existing)  SKIP_EXISTING=true; shift ;;
        --skip-setup)     SKIP_SETUP=true; shift ;;
        --keep-vm)        KEEP_VM=true; shift ;;
        --vm-dir)         VM_DIR="$2"; shift 2 ;;
        --webp-quality)   WEBP_QUALITY="$2"; shift 2 ;;
        --convert-only)   CONVERT_ONLY=true; shift ;;
        -h|--help)        sed -n '2,36p' "$0"; exit 0 ;;
        *) echo "Opção desconhecida: $1" >&2; exit 2 ;;
    esac
done

if [ "$SSH_PORT" = "2222" ]; then
    echo "ERRO: porta 2222 é reservada à VM do usuário. Use 2224 ou outra porta livre." >&2
    exit 2
fi

C_G=$'\033[1;32m'; C_R=$'\033[1;31m'; C_Y=$'\033[1;33m'; C_C=$'\033[1;36m'; C_0=$'\033[0m'
pass() { printf "${C_G}✓ PASS${C_0} %s\n" "$1"; }
fail() { printf "${C_R}✗ FAIL${C_0} %s\n" "$1" >&2; }
step() { printf "\n${C_C}=== %s ===${C_0}\n" "$1"; }

# Built-in 1..23 in exact Soberano ID order
BUILTIN_THEMES=(
    "1:nordic-slate"
    "2:cyberpunk-glow"
    "3:catppuccin-velvet"
    "4:japanese-minimalist"
    "5:everforest-mist"
    "6:crimson-eclipse"
    "7:aurora-soundstage"
    "8:tokyo-sakura"
    "9:glassmorphism-frost"
    "10:rog-cyber-hud"
    "11:swiss-editorial"
    "12:retro-terminal"
    "13:archipelago-float"
    "14:macos-dock"
    "15:stealth-dark"
    "16:blueprint-cyanotype"
    "17:portal-c137"
    "18:baphomet-sigil"
    "19:chronos-astrolabe"
    "20:radar-sonar"
    "21:origami-paper"
    "22:synthwave-tape"
    "23:biolum-reef"
)

# All 26 Store theme slugs (matching soberano-themes/registry.json)
STORE_THEMES=(
    "acrylic-studio-clean"
    "aero-cockpit"
    "alpine-sunlit"
    "amber-vfd-rack"
    "aperture-overgrown"
    "arctic-sonar"
    "black-mesa-hev"
    "cassette-80s"
    "celadon-porcelain"
    "city17-combine"
    "copper-astrolabe"
    "counter-strike-tactical"
    "cyanotype-cad-pro"
    "dota-ancients"
    "eink-broadsheet"
    "kyoto-mirror"
    "mannco-tf2"
    "neon-gridline"
    "obsidian-pillars"
    "phosphor-matrix"
    "ruled-looseleaf"
    "seraphim-ophanim"
    "solaris-frame"
    "teenage-field"
    "terracotta-clay"
    "yamanote-shinjuku"
)

# Default screens/tools captured for every one of the 48 themes (dark mode)
DEFAULT_TOOLS="desktop,dashboard,menu,files,audio,wallpaper,sysup,displays,overview,session,keybinds,hardware,polkit,shot,studio,lock,welcome"
[ -n "$TOOLS_FILTER" ] || TOOLS_FILTER="$DEFAULT_TOOLS"

DEFAULT_LAYOUT_TOOLS="files,audio,wallpaper,sysup,displays,overview,session,keybinds,hardware,polkit,shot,studio"
[ -n "$LAYOUT_TOOLS_FILTER" ] || LAYOUT_TOOLS_FILTER="$DEFAULT_LAYOUT_TOOLS"

convert_and_manifest() {
    local png_root="$1"
    local webp_root="$2"
    local quality="$3"
    step "Convertendo PNGs para WebP 1280x720 (q=${quality}) e gerando manifest.json"
    mkdir -p "$webp_root"
    python3 - "$png_root" "$webp_root" "$quality" <<'PY'
import json, os, sys, hashlib
from concurrent.futures import ThreadPoolExecutor
from PIL import Image

png_root, webp_root, quality = sys.argv[1], sys.argv[2], int(sys.argv[3])

SITE_KEY_MAP = {
    "nordic-slate": "nordic",
    "cyberpunk-glow": "cyberpunk",
    "catppuccin-velvet": "velvet",
    "japanese-minimalist": "zen",
    "everforest-mist": "everforest",
    "crimson-eclipse": "eclipse",
    "aurora-soundstage": "aurora",
    "tokyo-sakura": "sakura",
    "glassmorphism-frost": "frost",
    "rog-cyber-hud": "rog",
    "swiss-editorial": "swiss",
    "retro-terminal": "retro",
    "archipelago-float": "archipelago",
    "macos-dock": "macos",
    "stealth-dark": "stealth",
    "blueprint-cyanotype": "blueprint",
    "portal-c137": "portal",
    "baphomet-sigil": "baphomet",
    "chronos-astrolabe": "chronos",
    "radar-sonar": "sonar",
    "origami-paper": "origami",
    "synthwave-tape": "tape",
    "biolum-reef": "biolum",
}

jobs = []
for sub in ("themes", "layouts"):
    sdir = os.path.join(png_root, sub)
    if not os.path.isdir(sdir):
        continue
    for group in sorted(os.listdir(sdir)):
        gdir = os.path.join(sdir, group)
        if not os.path.isdir(gdir):
            continue
        for fn in sorted(os.listdir(gdir)):
            if not fn.endswith(".png"):
                continue
            src = os.path.join(gdir, fn)
            if os.path.getsize(src) < 1024:
                continue
            stem = fn[:-4]
            dst_dir = os.path.join(webp_root, sub, group)
            os.makedirs(dst_dir, exist_ok=True)
            dst = os.path.join(dst_dir, f"{stem}.webp")
            jobs.append((sub, group, stem, src, dst))

def convert_one(job):
    sub, group, stem, src, dst = job
    im = Image.open(src).convert("RGB")
    if im.size != (1280, 720):
        im = im.resize((1280, 720), Image.Resampling.LANCZOS)
    q = quality + 4 if (sub == "themes" and stem == "desktop") else quality
    im.save(dst, "WEBP", quality=min(q, 88), method=4)
    return (sub, group, stem, os.path.getsize(dst))

results = []
with ThreadPoolExecutor(max_workers=min(8, os.cpu_count() or 4)) as ex:
    for r in ex.map(convert_one, jobs):
        results.append(r)

themes_map = {}
layouts_map = {}
total_bytes = 0
for sub, group, stem, sz in results:
    total_bytes += sz
    if sub == "themes":
        themes_map.setdefault(group, []).append(stem)
    else:
        layouts_map.setdefault(group, []).append(stem)

manifest = {
    "version": 1,
    "mode": "dark",
    "light_mode_note": "Every theme also ships with light mode and a dedicated daylight wallpaper (Super + Ctrl + B); gallery captures dark mode only.",
    "resolution": "1280x720",
    "default_theme": "biolum-reef",
    "site_key_to_slug": {v: k for k, v in SITE_KEY_MAP.items()},
    "slug_to_site_key": {k: SITE_KEY_MAP.get(k, k) for k in sorted(themes_map)},
    "themes": {k: sorted(v) for k, v in sorted(themes_map.items())},
    "layouts": {k: sorted(v) for k, v in sorted(layouts_map.items())},
    "counts": {
        "themes": len(themes_map),
        "theme_shots": sum(len(v) for v in themes_map.values()),
        "layout_tools": len(layouts_map),
        "layout_shots": sum(len(v) for v in layouts_map.values()),
        "total_bytes": total_bytes,
    },
}
# For Store themes, site key == slug (already mapped above). Also ensure default -> biolum-reef
manifest["site_key_to_slug"]["default"] = "biolum-reef"

mpath = os.path.join(webp_root, "manifest.json")
with open(mpath, "w", encoding="utf-8") as f:
    json.dump(manifest, f, ensure_ascii=False, indent=2)
    f.write("\n")

print(f"Converted {len(results)} WebPs ({total_bytes / 1048576:.2f} MiB) -> {mpath}")
print(f"Themes: {manifest['counts']['themes']} ({manifest['counts']['theme_shots']} shots) | Layouts: {manifest['counts']['layout_tools']} tools ({manifest['counts']['layout_shots']} shots)")
PY
}

if [ "$CONVERT_ONLY" = true ]; then
    [ -n "$WEBP_DIR" ] || { fail "--convert-only exige --webp-dir"; exit 2; }
    convert_and_manifest "$OUT_DIR" "$WEBP_DIR" "$WEBP_QUALITY"
    exit 0
fi

mkdir -p "$OUT_DIR/themes" "$OUT_DIR/layouts"

vm_ssh() {
    sshpass -p soberano ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=10 -p "$SSH_PORT" soberano@localhost "$@"
}

if [ "$SKIP_SETUP" = false ]; then
    for req in qemu-system-x86_64 qemu-img sshpass python3; do
        command -v "$req" >/dev/null 2>&1 || { fail "Dependência ausente no host: $req"; exit 1; }
    done
    [ -f "$BASE_QCOW" ] || { fail "Imagem base ausente: $BASE_QCOW"; exit 1; }
    [ -f "$STORE_DIR/registry.json" ] || { fail "Catálogo ausente em $STORE_DIR"; exit 1; }

    QA_TMP_BASE="${SOBERANO_QA_TMPDIR:-/var/tmp}"
    [ -d "$QA_TMP_BASE" ] && [ -w "$QA_TMP_BASE" ] || QA_TMP_BASE="/tmp"
    if [ -n "$VM_DIR" ]; then
        mkdir -p "$VM_DIR"
        TMP_VM="$VM_DIR"
    else
        TMP_VM="$(mktemp -d "${QA_TMP_BASE}/soberano-fullgal-vm.XXXXXX")"
    fi

    cleanup() {
        if [ "$KEEP_VM" = false ]; then
            if [ -f "$TMP_VM/qemu.pid" ]; then
                kill "$(cat "$TMP_VM/qemu.pid")" 2>/dev/null || true
                sleep 0.5
            fi
            rm -rf "$TMP_VM"
        else
            printf "${C_Y}! VM mantida em %s (porta %s). Para encerrar: kill \$(cat %s/qemu.pid) && rm -rf %s${C_0}\n" \
                "$TMP_VM" "$SSH_PORT" "$TMP_VM" "$TMP_VM"
        fi
    }
    trap cleanup EXIT

    step "Subindo VM Arch descartável na porta $SSH_PORT (-cpu Nehalem)"
    cp /usr/share/edk2/x64/OVMF_VARS.4m.fd "$TMP_VM/ovmf-vars.fd"
    qemu-img create -q -f qcow2 -F qcow2 -b "$BASE_QCOW" "$TMP_VM/disk.qcow2"
    rm -f "$TMP_VM/qemu.pid"
    setsid qemu-system-x86_64 \
        -name "Soberano-FullGallery-VM" \
        -machine q35,accel=kvm \
        -enable-kvm \
        -cpu Nehalem \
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

    ready=0
    for _ in $(seq 1 60); do
        if vm_ssh "true" 2>/dev/null; then ready=1; break; fi
        sleep 1
    done
    [ "$ready" -eq 1 ] || { fail "Timeout aguardando SSH na porta $SSH_PORT"; cat "$TMP_VM/qemu.log" >&2; exit 1; }
    pass "VM descartável pronta via SSH na porta $SSH_PORT"

    # Stage Store catalog locally (packages + previews + registry rewritten to 127.0.0.1:18765)
    DIST_DIR="$TMP_VM/store-dist"
    rm -rf "$DIST_DIR"
    mkdir -p "$DIST_DIR"
    cp -a "$STORE_DIR/packages" "$STORE_DIR/previews" "$STORE_DIR/registry.json" "$DIST_DIR/"
    sed -i "s#https://raw.githubusercontent.com/ViniciusPHDU20/soberano-themes/main#http://127.0.0.1:18765#g" "$DIST_DIR/registry.json"
    tar -C "$DIST_DIR" -cf - . | vm_ssh "bash -c 'rm -rf /tmp/qa-store-dist && mkdir -p /tmp/qa-store-dist && tar -xf - -C /tmp/qa-store-dist'"
    pass "Catálogo local da Loja (25 pacotes + previews + registry) enviado para a VM"

    # Stage clean HEAD snapshot (never host-local runtime files)
    STAGE_DIR="$TMP_VM/dotfiles-stage"
    rm -rf "$STAGE_DIR"
    mkdir -p "$STAGE_DIR"
    git -C "$REPO_DIR" archive HEAD | tar -x -C "$STAGE_DIR"
    # Include this script if uncommitted
    if [ -f "$REPO_DIR/tools/capture-theme-gallery.sh" ]; then
        mkdir -p "$STAGE_DIR/tools"
        cp -a "$REPO_DIR/tools/capture-theme-gallery.sh" "$STAGE_DIR/tools/capture-theme-gallery.sh"
    fi
    tar -C "$STAGE_DIR" -cf - . | vm_ssh "bash -c 'rm -rf ~/dotfiles && mkdir -p ~/dotfiles && tar -xf - -C ~/dotfiles && cd ~/dotfiles && git init -q'"

    t0=$(date +%s)
    if vm_ssh "bash -lc 'cd ~/dotfiles && TERM=xterm-kitty ./install.sh --auto'" >"$TMP_VM/install.log" 2>&1; then
        pass "Instalação limpa Arch concluída em $(( $(date +%s) - t0 ))s"
    else
        fail "Instalação limpa falhou! Últimas 40 linhas de $TMP_VM/install.log:"
        tail -n 40 "$TMP_VM/install.log" >&2
        exit 1
    fi

    # Boot real greetd -> start-hyprland -> soberano-bar session
    vm_ssh 'bash -s' <<'BOOT_SH'
set -euo pipefail
sudo tee -a /etc/greetd/config.toml >/dev/null <<'EOF'

[initial_session]
command = "start-hyprland"
user = "soberano"
EOF
sudo systemctl start greetd.service
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
for _ in $(seq 1 80); do
    sig=$(ls -1t "$XDG_RUNTIME_DIR/hypr" 2>/dev/null | head -n1 || true)
    wdisp=$(ls -1 "$XDG_RUNTIME_DIR"/wayland-* 2>/dev/null | grep -v "\.lock$" | head -n1 | xargs -r basename || true)
    if [ -n "$sig" ] && [ -n "$wdisp" ]; then
        export HYPRLAND_INSTANCE_SIGNATURE="$sig" WAYLAND_DISPLAY="$wdisp"
        if hyprctl layers 2>/dev/null | grep -q "soberano-bar-"; then
            break
        fi
    fi
    sleep 0.5
done
# Pre-install all 25 Store themes once via local HTTP (SHA-256 verified, no --apply toast loop)
python3 -m http.server 18765 --bind 127.0.0.1 --directory /tmp/qa-store-dist >/tmp/qa-store-http.log 2>&1 &
HTTP_PID=$!
trap 'kill "$HTTP_PID" 2>/dev/null || true' EXIT
for _ in $(seq 1 40); do
    curl -fsS http://127.0.0.1:18765/registry.json >/dev/null 2>&1 && break
    sleep 0.25
done
export SOBERANO_STORE_URL="http://127.0.0.1:18765/registry.json"
for slug in $(jq -r '.themes[].slug // .themes[].id' /tmp/qa-store-dist/registry.json 2>/dev/null || python3 -c "import json; print('\n'.join(t.get('slug') or t['id'] for t in json.load(open('/tmp/qa-store-dist/registry.json'))['themes']))"); do
    if [ ! -d "$HOME/.local/share/soberano/themes/${slug}" ]; then
        ~/dotfiles/scripts/soberano-theme-rs store install "$slug" >>/tmp/qa-store-install.log 2>&1 || {
            echo "STORE_INSTALL_FAIL=$slug" >&2
            exit 1
        }
    fi
done
# Also ensure sample windows exist for overview capture (non-blocking)
sleep 0.5
echo "STORE_INSTALLED=$(ls -1d "$HOME/.local/share/soberano/themes"/*/ 2>/dev/null | wc -l)"
BOOT_SH
    pass "Sessão gráfica ativa e 25 temas da Loja pré-instalados"
else
    step "Reutilizando VM já ativa na porta $SSH_PORT (--skip-setup)"
    vm_ssh "true" || { fail "Não foi possível conectar via SSH na porta $SSH_PORT"; exit 1; }
    pass "Conexão SSH OK na porta $SSH_PORT"
fi

# Build theme selector list (format: "sel|canonical-slug")
THEME_ITEMS=()
all_specs=()
for b in "${BUILTIN_THEMES[@]}"; do
    id="${b%%:*}"; slug="${b#*:}"
    all_specs+=("${id}|${slug}")
done
for s in "${STORE_THEMES[@]}"; do
    all_specs+=("ext:${s}|${s}")
done

if [ -n "$THEMES_FILTER" ]; then
    IFS=',' read -r -a wanted <<< "$THEMES_FILTER"
    for w in "${wanted[@]}"; do
        w="$(echo "$w" | xargs)"
        [ -n "$w" ] || continue
        found=""
        for sp in "${all_specs[@]}"; do
            if [ "${sp#*|}" = "$w" ] || [ "${sp%%|*}" = "$w" ]; then
                found="$sp"; break
            fi
        done
        if [ -n "$found" ]; then
            THEME_ITEMS+=("$found")
        else
            fail "Tema desconhecido em --themes: $w"
            exit 2
        fi
    done
else
    THEME_ITEMS=("${all_specs[@]}")
fi

# Pre-seed skip list (already existing PNGs on host when --skip-existing is set)
SKIP_FILE="$OUT_DIR/.skip-existing.txt"
: > "$SKIP_FILE"
if [ "$SKIP_EXISTING" = true ]; then
    (cd "$OUT_DIR" && find themes layouts -name '*.png' -size +1024c 2>/dev/null | sort) > "$SKIP_FILE" || true
    pass "Retomada ativa: $(wc -l < "$SKIP_FILE") PNGs já existentes serão pulados"
fi
vm_ssh "mkdir -p /tmp/fullgal-work"
cat "$SKIP_FILE" | vm_ssh "cat > /tmp/fullgal-work/skip.txt"

# Capture inside VM and stream PNGs back incrementally per theme/tool (so partial progress survives any failure)
step "Executando captura (only_layouts=$ONLY_LAYOUTS, no_layouts=$NO_LAYOUTS, temas=${#THEME_ITEMS[@]})"

# Upload remote capture helper script
vm_ssh "cat > /tmp/fullgal-work/run_cap.sh && chmod +x /tmp/fullgal-work/run_cap.sh" <<'REMOTE_HELPER'
#!/usr/bin/env bash
set -euo pipefail
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export HYPRLAND_INSTANCE_SIGNATURE=$(ls -1t "$XDG_RUNTIME_DIR/hypr" | head -n1)
export WAYLAND_DISPLAY=$(ls -1 "$XDG_RUNTIME_DIR"/wayland-* | grep -v "\.lock$" | head -n1 | xargs -r basename)
export DBUS_SESSION_BUS_ADDRESS="unix:path=${XDG_RUNTIME_DIR}/bus"
export GSK_RENDERER="${GSK_RENDERER:-cairo}"

# Create deterministic showcase folders/files so Soberano Files & Shot look rich
mkdir -p "$HOME/Documentos/Projetos" "$HOME/Documentos/Capturas" "$HOME/Documentos/Scripts" "$HOME/Imagens/Capturas" "$HOME/Downloads" "$HOME/Músicas"
cat > "$HOME/Documentos/arquitetura.md" <<'DOC_MD'
# Soberano — Desktop Wayland em Rust

## Pilha Principal
- Compositor: Hyprland (configuração modular em Lua)
- Barra & HUDs: Wayle 0.7.1 + soberano-theme-hud-rs (GTK4 + Cairo)
- Cores dinâmicas: Matugen (Material You em tempo real)
- Áudio nativo: soberano-audiod-rs (PipeWire RPC + Mixer GTK4)
- Arquivos: soberano-files-rs (ListView/GridView virtualizado)
DOC_MD
printf "Wayland + Hyprland + Matugen + Rust\nZero hardcode · 48 temas · 120 layouts\n" > "$HOME/Documentos/notas.txt"
printf "[package]\nname = \"soberano\"\nversion = \"2.10.4\"\nedition = \"2021\"\n" > "$HOME/Documentos/Cargo.toml"
printf "#!/usr/bin/env bash\necho 'Soberano Pipeline OK'\n" > "$HOME/Documentos/pipeline.sh"
chmod +x "$HOME/Documentos/pipeline.sh"
if [ -f "$HOME/dotfiles/assets/wallpapers/Bioluminescent_Reef.webp" ]; then
    cp -f "$HOME/dotfiles/assets/wallpapers/Bioluminescent_Reef.webp" "$HOME/Documentos/recife-preview.webp"
fi
if [ -f "$HOME/dotfiles/assets/wallpapers/Cyberpunk_Neon_City.webp" ]; then
    cp -f "$HOME/dotfiles/assets/wallpapers/Cyberpunk_Neon_City.webp" "$HOME/Documentos/neon-preview.webp"
fi

SHOT_CMD=""
if command -v grim >/dev/null 2>&1; then
    SHOT_CMD="grim"
fi

take_shot() {
    local out="$1"
    mkdir -p "$(dirname "$out")"
    if [ -n "$SHOT_CMD" ]; then
        grim "$out" >/dev/null 2>&1 && [ -s "$out" ]
    else
        ~/dotfiles/scripts/soberano-shot-rs --output "$out" >/dev/null 2>&1 && [ -s "$out" ]
    fi
}

wait_no_notify() {
    for _ in $(seq 1 28); do
        if ! hyprctl layers 2>/dev/null | grep -qE "soberano-notify|mako|swaync|dunst"; then
            return 0
        fi
        sleep 0.2
    done
    return 0
}

wait_layer() {
    local pat="$1" max="${2:-32}"
    for _ in $(seq 1 "$max"); do
        if hyprctl layers 2>/dev/null | grep -qE "$pat"; then
            return 0
        fi
        sleep 0.12
    done
    return 1
}

wait_client() {
    local pat="$1" max="${2:-35}"
    for _ in $(seq 1 "$max"); do
        if hyprctl clients 2>/dev/null | grep -qiE "$pat"; then
            return 0
        fi
        sleep 0.12
    done
    return 1
}

kill_tools() {
    pkill -f 'soberano-dashboard-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-launcher-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-files-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-audiod.*gui' >/dev/null 2>&1 || true
    pkill -f 'soberano-audio$' >/dev/null 2>&1 || true
    pkill -f 'wallpaper-picker-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-sysup-rs' >/dev/null 2>&1 || true
    pkill -f 'display-picker-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-overview-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-session-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-keybinds-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-hardware-menu-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-polkit-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-shot-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-theme-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-lock-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-welcome-rs' >/dev/null 2>&1 || true
    pkill -f 'soberano-steam-rs' >/dev/null 2>&1 || true
    sleep 0.25
}

ensure_overview_windows() {
    # Open 2 lightweight terminals in background only if client count < 2 for overview capture
    local n
    n=$(hyprctl clients -j 2>/dev/null | grep -c '"address"' || true)
    if [ "${n:-0}" -lt 2 ] && command -v kitty >/dev/null 2>&1; then
        systemd-run --user --scope --quiet -- kitty --title "Soberano Terminal" bash -lc 'echo "Soberano Wayland em Rust"; sleep 300' >/dev/null 2>&1 &
        systemd-run --user --scope --quiet -- kitty --title "System Monitor" bash -lc 'uname -a; sleep 300' >/dev/null 2>&1 &
        sleep 0.8
    fi
}

cleanup_overview_windows() {
    pkill -f 'sleep 300' >/dev/null 2>&1 || true
    sleep 0.15
}

launch_and_capture() {
    local tool="$1" out="$2"
    local settle="0.65"
    case "$tool" in
        desktop)
            kill_tools
            wait_no_notify
            sleep 0.35
            take_shot "$out"
            return $?
            ;;
        dashboard)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-dashboard-rs >/dev/null 2>&1 &
            wait_layer "soberano-dashboard" 32 || return 1
            settle="0.75"
            ;;
        menu)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-launcher-rs >/dev/null 2>&1 &
            wait_layer "soberano-launcher" 32 || return 1
            settle="0.65"
            ;;
        files)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-files-rs "$HOME/Documentos" >/dev/null 2>&1 &
            wait_client "soberano-files|Soberano Files|files" 35 || return 1
            settle="0.80"
            ;;
        audio)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-audiod-rs gui >/dev/null 2>&1 &
            wait_client "soberano-audio|Soberano Audio|audio" 40 || wait_layer "soberano-audio" 12 || return 1
            settle="0.90"
            ;;
        wallpaper)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/wallpaper-picker-rs >/dev/null 2>&1 &
            wait_layer "soberano-wallpaper-picker" 38 || wait_client "wallpaper" 15 || return 1
            settle="1.10"
            ;;
        sysup)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-sysup-rs >/dev/null 2>&1 &
            wait_layer "soberano-sysup" 35 || wait_client "sysup|updates" 15 || return 1
            settle="0.85"
            ;;
        displays)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/display-picker-rs >/dev/null 2>&1 &
            wait_layer "display-picker|soberano-display" 20 || wait_client "display|monitor" 25 || return 1
            settle="0.80"
            ;;
        overview)
            ensure_overview_windows
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-overview-rs --open >/dev/null 2>&1 &
            wait_layer "soberano-overview" 32 || { cleanup_overview_windows; return 1; }
            settle="0.75"
            ;;
        session)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-session-rs >/dev/null 2>&1 &
            wait_layer "soberano-session" 32 || return 1
            settle="0.65"
            ;;
        keybinds)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-keybinds-rs >/dev/null 2>&1 &
            wait_layer "soberano-keybinds" 32 || return 1
            settle="0.75"
            ;;
        hardware)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-hardware-menu-rs >/dev/null 2>&1 &
            wait_layer "soberano-hardware-menu" 32 || return 1
            settle="0.70"
            ;;
        polkit)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-polkit-rs --preview >/dev/null 2>&1 &
            wait_layer "soberano-polkit" 32 || return 1
            settle="0.65"
            ;;
        shot)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-shot-rs --full >/dev/null 2>&1 &
            wait_client "soberano-shot|Editor|Captura" 28 || wait_layer "soberano-shot" 16 || return 1
            settle="0.80"
            ;;
        studio)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-theme-rs >/dev/null 2>&1 &
            wait_layer "soberano-theme-studio" 38 || wait_client "Soberano Studio|soberano-theme" 15 || return 1
            settle="1.25"
            ;;
        lock)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-lock-rs --greeter-preview >/dev/null 2>&1 &
            wait_layer "soberano-greeter|soberano-lock|gtklock" 20 || wait_client "soberano-greeter|soberano-lock" 20 || sleep 1.2
            settle="1.10"
            ;;
        welcome)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-welcome-rs --page 0 >/dev/null 2>&1 &
            wait_client "soberano-welcome|Bem-vindo|Soberano" 35 || wait_layer "soberano-welcome" 12 || return 1
            settle="0.90"
            ;;
        steam)
            systemd-run --user --scope --quiet -- ~/dotfiles/scripts/soberano-steam-rs --customize >/dev/null 2>&1 &
            wait_client "soberano-steam|Steam" 35 || return 1
            settle="1.00"
            ;;
        *)
            echo "UNKNOWN_TOOL=$tool" >&2
            return 2
            ;;
    esac

    sleep "$settle"
    wait_no_notify
    local rc=0
    take_shot "$out" || rc=1
    kill_tools
    if [ "$tool" = "overview" ]; then
        cleanup_overview_windows
    fi
    return $rc
}

MODE="$1"
shift

case "$MODE" in
    theme)
        SEL="$1"; SLUG="$2"; TOOLS_CSV="$3"
        kill_tools
        ~/dotfiles/scripts/soberano-theme-rs ferramentas reset >/dev/null 2>&1 || true
        # Explicitly apply dark mode (no light-mode photos per gallery contract)
        ~/dotfiles/scripts/soberano-theme-rs "$SEL" dark >/tmp/fullgal-work/apply.log 2>&1 || {
            echo "FAIL APPLY $SLUG ($SEL): $(tail -n 2 /tmp/fullgal-work/apply.log | tr '\n' ' ')" >&2
            exit 1
        }
        sleep 1.4
        wait_no_notify
        # Verify dark mode flag & record real Matugen palette for site CSS
        is_light=$(cat ~/.cache/soberano_matugen_light.txt 2>/dev/null | tr -d '[:space:]' || echo "false")
        rm -rf "/tmp/fullgal-work/out/themes/${SLUG}"
        mkdir -p "/tmp/fullgal-work/out/themes/${SLUG}"
        if [ -f "$HOME/.config/gtk-4.0/colors.css" ]; then
            grep '^@define-color ' "$HOME/.config/gtk-4.0/colors.css" > "/tmp/fullgal-work/out/themes/${SLUG}/_palette.css" || true
        fi
        if [ -f "$HOME/.cache/soberano_active_theme_ui.toml" ]; then
            cp -f "$HOME/.cache/soberano_active_theme_ui.toml" "/tmp/fullgal-work/out/themes/${SLUG}/_ui.toml" || true
        fi
        ok_n=0; fail_n=0; skip_n=0
        IFS=',' read -r -a tarr <<< "$TOOLS_CSV"
        for tool in "${tarr[@]}"; do
            rel="themes/${SLUG}/${tool}.png"
            if grep -qxF "$rel" /tmp/fullgal-work/skip.txt 2>/dev/null; then
                skip_n=$((skip_n + 1))
                continue
            fi
            out="/tmp/fullgal-work/out/${rel}"
            if launch_and_capture "$tool" "$out"; then
                ok_n=$((ok_n + 1))
            else
                fail_n=$((fail_n + 1))
                echo "FAIL_SHOT ${SLUG}/${tool}" >&2
            fi
        done
        echo "THEME_DONE ${SLUG} light=${is_light} ok=${ok_n} skip=${skip_n} fail=${fail_n}"
        ;;
    layouts)
        BASE_SEL="$1"; LAYOUT_TOOLS_CSV="$2"
        kill_tools
        ~/dotfiles/scripts/soberano-theme-rs ferramentas reset >/dev/null 2>&1 || true
        ~/dotfiles/scripts/soberano-theme-rs "$BASE_SEL" dark >/tmp/fullgal-work/apply.log 2>&1 || exit 1
        sleep 1.6
        wait_no_notify
        rm -rf /tmp/fullgal-work/out/layouts
        mkdir -p /tmp/fullgal-work/out/layouts
        declare -A LAYOUTS=(
            [files]="auto clean compact studio cyber commander gallery focus bottom-bar right-sidebar"
            [audio]="auto console split compact rack streamer grid minimal sidebar patchbay"
            [wallpaper]="auto gallery banner mirrored cinema wall strip compact wide-split showcase"
            [sysup]="auto wide dock compact dock-left banner-top cards-row split-flipped terminal minimal"
            [displays]="auto split wide compact split-right list dock-right dock-left ultra focused"
            [overview]="auto strip focus dock-top dock-bottom cinema quad tower panorama compact"
            [session]="auto dock medallions vertical hero-2x3 top-bar bottom-dock split-info terminal pills"
            [keybinds]="auto wall single sidebar sidebar-right compact mega-wall dock-left dock-right sheet"
            [hardware]="auto dashboard cockpit compact top-left bottom-right bottom-cockpit sidebar-right wide-split micro"
            [polkit]="auto split banner compact split-right bottom-banner tower terminal wide-card corner"
            [shot]="auto bottom rail compact rail-right bottom-pill studio-split minimal wide-dock flipped-studio"
            [studio]="auto sidebar showcase compact sidebar-right bottom-nav minimal editorial wall sidebar-cinema"
        )
        ok_n=0; fail_n=0; skip_n=0
        IFS=',' read -r -a larr <<< "$LAYOUT_TOOLS_CSV"
        for tool in "${larr[@]}"; do
            if [ "$tool" = "audio" ]; then
                ~/dotfiles/scripts/soberano-audiod-rs channel create jogos --name "Jogos" --volume 88 >/dev/null 2>&1 || true
                ~/dotfiles/scripts/soberano-audiod-rs channel create voz --name "Voz & Discord" --volume 74 >/dev/null 2>&1 || true
                ~/dotfiles/scripts/soberano-audiod-rs channel create musica --name "Música" --volume 62 >/dev/null 2>&1 || true
                sleep 0.5
            fi
            for lay in ${LAYOUTS[$tool]}; do
                rel="layouts/${tool}/${lay}.png"
                if grep -qxF "$rel" /tmp/fullgal-work/skip.txt 2>/dev/null; then
                    skip_n=$((skip_n + 1))
                    continue
                fi
                ~/dotfiles/scripts/soberano-theme-rs ferramentas "$tool" auto auto "$lay" >/dev/null 2>&1 || true
                out="/tmp/fullgal-work/out/${rel}"
                if launch_and_capture "$tool" "$out"; then
                    ok_n=$((ok_n + 1))
                else
                    fail_n=$((fail_n + 1))
                    echo "FAIL_LAYOUT ${tool}/${lay}" >&2
                fi
            done
            if [ "$tool" = "audio" ]; then
                ~/dotfiles/scripts/soberano-audiod-rs channel remove musica >/dev/null 2>&1 || true
                ~/dotfiles/scripts/soberano-audiod-rs channel remove voz >/dev/null 2>&1 || true
                ~/dotfiles/scripts/soberano-audiod-rs channel remove jogos >/dev/null 2>&1 || true
                sleep 0.3
            fi
            ~/dotfiles/scripts/soberano-theme-rs ferramentas "$tool" auto auto auto >/dev/null 2>&1 || true
        done
        ~/dotfiles/scripts/soberano-theme-rs ferramentas reset >/dev/null 2>&1 || true
        echo "LAYOUTS_DONE ok=${ok_n} skip=${skip_n} fail=${fail_n}"
        ;;
esac
REMOTE_HELPER

total_fail=0

if [ "$ONLY_LAYOUTS" = false ]; then
    for sp in "${THEME_ITEMS[@]}"; do
        sel="${sp%%|*}"; slug="${sp#*|}"
        t_start=$(date +%s)
        # Skip whole theme remotely if every requested tool + palette already exists
        if [ "$SKIP_EXISTING" = true ]; then
            missing=0
            IFS=',' read -r -a tarr <<< "$TOOLS_FILTER"
            for tool in "${tarr[@]}"; do
                [ -s "$OUT_DIR/themes/${slug}/${tool}.png" ] || missing=$((missing + 1))
            done
            [ -s "$OUT_DIR/themes/${slug}/_palette.css" ] || missing=$((missing + 1))
            if [ "$missing" -eq 0 ]; then
                printf "${C_Y}SKIP${C_0} theme=%s (todos os %d PNGs já existem)\n" "$slug" "${#tarr[@]}"
                continue
            fi
        fi
        if line=$(vm_ssh "/tmp/fullgal-work/run_cap.sh theme '$sel' '$slug' '$TOOLS_FILTER'" 2>"$OUT_DIR/.err-${slug}.log"); then
            mkdir -p "$OUT_DIR/themes/${slug}"
            vm_ssh "tar -C '/tmp/fullgal-work/out/themes/${slug}' -cf - ." | tar -xf - -C "$OUT_DIR/themes/${slug}"
            vm_ssh "rm -rf '/tmp/fullgal-work/out/themes/${slug}'" >/dev/null 2>&1 || true
            dt=$(( $(date +%s) - t_start ))
            printf "${C_G}OK  ${C_0} %-26s | %s | %ds\n" "$slug" "$line" "$dt"
            if [ -s "$OUT_DIR/.err-${slug}.log" ]; then
                cat "$OUT_DIR/.err-${slug}.log" >&2
                total_fail=$((total_fail + 1))
            fi
            rm -f "$OUT_DIR/.err-${slug}.log"
        else
            fail "theme=${slug} falhou! $(cat "$OUT_DIR/.err-${slug}.log" 2>/dev/null | tr '\n' ' ')"
            total_fail=$((total_fail + 1))
        fi
    done
fi

if [ "$NO_LAYOUTS" = false ]; then
    layout_sel="23"
    for sp in "${all_specs[@]}"; do
        if [ "${sp#*|}" = "$LAYOUT_THEME" ]; then layout_sel="${sp%%|*}"; break; fi
    done
    t_start=$(date +%s)
    if line=$(vm_ssh "/tmp/fullgal-work/run_cap.sh layouts '$layout_sel' '$LAYOUT_TOOLS_FILTER'" 2>"$OUT_DIR/.err-layouts.log"); then
        mkdir -p "$OUT_DIR/layouts"
        vm_ssh "tar -C '/tmp/fullgal-work/out/layouts' -cf - ." | tar -xf - -C "$OUT_DIR/layouts"
        vm_ssh "rm -rf '/tmp/fullgal-work/out/layouts'" >/dev/null 2>&1 || true
        dt=$(( $(date +%s) - t_start ))
        printf "${C_G}OK  ${C_0} layouts(%s) | %s | %ds\n" "$LAYOUT_THEME" "$line" "$dt"
        if [ -s "$OUT_DIR/.err-layouts.log" ]; then
            cat "$OUT_DIR/.err-layouts.log" >&2
            total_fail=$((total_fail + 1))
        fi
        rm -f "$OUT_DIR/.err-layouts.log"
    else
        fail "layouts falhou! $(cat "$OUT_DIR/.err-layouts.log" 2>/dev/null | tr '\n' ' ')"
        total_fail=$((total_fail + 1))
    fi
fi

if [ -n "$WEBP_DIR" ]; then
    convert_and_manifest "$OUT_DIR" "$WEBP_DIR" "$WEBP_QUALITY"
fi

png_count=$(find "$OUT_DIR/themes" "$OUT_DIR/layouts" -name '*.png' -size +1024c 2>/dev/null | wc -l)
step "Resumo da captura"
printf "PNGs válidos: %d | Falhas/avisos: %d | Diretório: %s\n" "$png_count" "$total_fail" "$OUT_DIR"
[ "$total_fail" -eq 0 ]
