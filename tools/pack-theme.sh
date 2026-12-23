#!/usr/bin/env bash
# ==============================================================================
# Soberano Theme Store Packager
# Empacota um diretório de tema declarativo (`theme.toml` + `wallpaper.webp` +
# opcionais `preview.webp`, `bar.scss`, `shader.glsl`) em `.tar.zst` determinístico,
# calcula o SHA-256 exato e gera/atualiza o `registry.json` da Loja GitHub.
#
# Uso:
#   tools/pack-theme.sh <dir_tema> <dir_saida> [base_url]
# Exemplo:
#   tools/pack-theme.sh ./meus-temas/dual-obsidian ./dist \
#       https://raw.githubusercontent.com/ViniciusPHDU20/soberano-themes/main
# ==============================================================================
set -euo pipefail

if [ $# -lt 2 ]; then
    echo "Uso: $0 <dir_tema> <dir_saida> [base_url]" >&2
    exit 1
fi

SRC_DIR="$(readlink -f "$1")"
OUT_DIR="$(mkdir -p "$2" && readlink -f "$2")"
BASE_URL="${3:-https://raw.githubusercontent.com/ViniciusPHDU20/soberano-themes/main}"
BASE_URL="${BASE_URL%/}"

MANIFEST="$SRC_DIR/theme.toml"
[ -f "$MANIFEST" ] || { echo "✗ theme.toml não encontrado em $SRC_DIR" >&2; exit 1; }

# Extract validated metadata from theme.toml using Python (build-time packaging helper)
DARK_PREVIEW=""
eval "$(python3 - "$MANIFEST" "$SRC_DIR" <<'PY'
import pathlib, re, shlex, sys

manifest = pathlib.Path(sys.argv[1])
src_dir = pathlib.Path(sys.argv[2])
raw = manifest.read_text(encoding="utf-8")

def get_str(key, default=""):
    m = re.search(rf'(?m)^\s*{re.escape(key)}\s*=\s*"([^"]*)"', raw)
    return m.group(1).strip() if m else default

slug = get_str("slug", src_dir.name)
name = get_str("name")
tagline = get_str("tagline") or get_str("subtitle")
author = get_str("author", "Soberano")
version = get_str("version", "1.0.0")
wallpaper = get_str("wallpaper", "wallpaper.webp")
preview = get_str("preview", "")
bar_scss = get_str("bar_scss", "")
shader = get_str("shader", "off")

m_tags = re.search(r'(?m)^\s*tags\s*=\s*\[([^\]]*)\]', raw)
tags = [t.strip().strip('"\'') for t in m_tags.group(1).split(",") if t.strip().strip('"\'')] if m_tags else []

assert re.fullmatch(r'[a-z0-9](?:[a-z0-9-]{0,46}[a-z0-9])?', slug) and "--" not in slug, f"slug inválido: {slug}"
assert name, "campo 'name' obrigatório ausente"
assert (src_dir / wallpaper).is_file(), f"wallpaper ausente: {wallpaper}"

if bar_scss:
    scss_path = src_dir / bar_scss
    assert scss_path.is_file(), f"bar_scss ausente: {bar_scss}"
    scss_text = re.sub(r'/\*.*?\*/', '', scss_path.read_text(encoding="utf-8"), flags=re.S)
    scss_text = re.sub(r'//.*', '', scss_text)
    bad_hex = re.findall(r'#[0-9a-fA-F]{3,8}\b', scss_text)
    assert not bad_hex, f"bar_scss contém cores hex fixas não permitidas: {bad_hex[:5]}"

if shader.endswith(".glsl"):
    sh_path = src_dir / shader
    assert sh_path.is_file(), f"shader ausente: {shader}"
    first_line = next((l.strip() for l in sh_path.read_text(encoding="utf-8").splitlines() if l.strip()), "")
    assert first_line == "#version 300 es", f"shader deve iniciar com #version 300 es (encontrado: {first_line!r})"

# Optional `[dark]` / `[light]` variants (dual-polarity themes)
def parse_variant(section_name):
    preview_out = ""
    m_var = re.search(rf'(?ms)^[ \t]*\[{section_name}\][ \t]*\n(.*?)(?=^[ \t]*\[|\Z)', raw)
    if not m_var:
        return preview_out
    body = m_var.group(1)
    def get_var(key):
        m = re.search(rf'(?m)^\s*{re.escape(key)}\s*=\s*"([^"]*)"', body)
        return m.group(1).strip() if m else ""
    v_wp = get_var("wallpaper")
    assert v_wp, f"[{section_name}] requer wallpaper"
    assert re.fullmatch(r'[A-Za-z0-9._/-]+', v_wp) and not v_wp.startswith('/') and '..' not in v_wp.split('/'), f"{section_name} wallpaper inseguro: {v_wp}"
    assert (src_dir / v_wp).is_file(), f"wallpaper {section_name} ausente: {v_wp}"
    v_prev = get_var("preview")
    if v_prev:
        assert re.fullmatch(r'[A-Za-z0-9._/-]+', v_prev) and '..' not in v_prev.split('/'), f"preview {section_name} inseguro: {v_prev}"
        assert (src_dir / v_prev).is_file(), f"preview {section_name} ausente: {v_prev}"
        preview_out = v_prev
    v_sh = get_var("shader")
    if v_sh:
        assert v_sh.endswith(".glsl") and '..' not in v_sh.split('/'), f"shader {section_name} inválido: {v_sh}"
        v_path = src_dir / v_sh
        assert v_path.is_file(), f"shader {section_name} ausente: {v_sh}"
        v_first = next((l.strip() for l in v_path.read_text(encoding="utf-8").splitlines() if l.strip()), "")
        assert v_first == "#version 300 es", f"shader {section_name} deve iniciar com #version 300 es (encontrado: {v_first!r})"
    v_ico = get_var("icon_theme")
    if v_ico:
        assert re.fullmatch(r'[A-Za-z0-9._ -]{1,64}', v_ico), f"icon_theme {section_name} inválido: {v_ico}"
    return preview_out

dark_preview = parse_variant("dark")
light_preview = parse_variant("light")

for k, v in [
    ("SLUG", slug), ("NAME", name), ("TAGLINE", tagline), ("AUTHOR", author),
    ("VERSION", version), ("WALLPAPER", wallpaper), ("PREVIEW", preview),
    ("TAGS_CSV", ",".join(tags)), ("DARK_PREVIEW", dark_preview), ("LIGHT_PREVIEW", light_preview),
]:
    print(f"{k}={shlex.quote(v)}")
PY
)"

mkdir -p "$OUT_DIR/packages" "$OUT_DIR/previews"

# Copy or generate lightweight 480x270 preview WebP for the Store grid
PREVIEW_DST="$OUT_DIR/previews/${SLUG}.webp"
if [ -n "$PREVIEW" ] && [ -f "$SRC_DIR/$PREVIEW" ]; then
    cp -f "$SRC_DIR/$PREVIEW" "$PREVIEW_DST"
elif command -v magick >/dev/null 2>&1; then
    magick "$SRC_DIR/$WALLPAPER" -filter Lanczos -resize 480x270^ -gravity center -extent 480x270 -quality 84 "$PREVIEW_DST"
else
    cp -f "$SRC_DIR/$WALLPAPER" "$PREVIEW_DST"
fi

# Optional dark/light variant previews in the catalog previews/ folder (backward-compatible assets)
if [ -n "$DARK_PREVIEW" ] && [ -f "$SRC_DIR/$DARK_PREVIEW" ]; then
    cp -f "$SRC_DIR/$DARK_PREVIEW" "$OUT_DIR/previews/${SLUG}-dark.webp"
fi
if [ -n "$LIGHT_PREVIEW" ] && [ -f "$SRC_DIR/$LIGHT_PREVIEW" ]; then
    cp -f "$SRC_DIR/$LIGHT_PREVIEW" "$OUT_DIR/previews/${SLUG}-light.webp"
fi

ARCHIVE_PATH="$OUT_DIR/packages/${SLUG}.tar.zst"
tar --sort=name --owner=0 --group=0 --numeric-owner --zstd -cf "$ARCHIVE_PATH" -C "$SRC_DIR" .

SHA256="$(sha256sum "$ARCHIVE_PATH" | awk '{print $1}')"
SIZE_BYTES="$(stat -c %s "$ARCHIVE_PATH")"
TODAY="$(date +%F)"

python3 - "$OUT_DIR/registry.json" "$SLUG" "$NAME" "$TAGLINE" "$AUTHOR" "$VERSION" "$SIZE_BYTES" "$TAGS_CSV" "$BASE_URL" "$SHA256" "$TODAY" <<'PY'
import json, pathlib, sys

reg_path = pathlib.Path(sys.argv[1])
slug, name, tagline, author, version, size_s, tags_csv, base_url, sha256, today = sys.argv[2:]
tags = [t for t in tags_csv.split(",") if t]

if reg_path.is_file():
    reg = json.loads(reg_path.read_text(encoding="utf-8"))
else:
    reg = {"schema": 1, "updated_at": today, "themes": []}

entry = {
    "slug": slug,
    "name": name,
    "tagline": tagline,
    "author": author,
    "version": version,
    "size_bytes": int(size_s),
    "tags": tags,
    "preview_url": f"{base_url}/previews/{slug}.webp",
    "archive_url": f"{base_url}/packages/{slug}.tar.zst",
    "sha256": sha256,
}

themes = [t for t in reg.get("themes", []) if t.get("slug") != slug]
themes.append(entry)
themes.sort(key=lambda t: t["slug"])
reg["schema"] = 1
reg["updated_at"] = today
reg["themes"] = themes

reg_path.write_text(json.dumps(reg, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
PY

printf "✓ Empacotado: %s (%s bytes)\n  SHA-256: %s\n  Catálogo: %s\n" \
    "$ARCHIVE_PATH" "$SIZE_BYTES" "$SHA256" "$OUT_DIR/registry.json"
