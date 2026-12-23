#version 300 es
// Washi Zen — handmade mulberry paper scroll: visible kozo fibers, warm tea-stain
// grade, brushed enso circle, bamboo culms on the right edge, sumi frame and hanko.
// Static (no time uniform), so Hyprland only redraws on damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.72, 0.34, 0.22);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.96, 0.92, 0.82);
const vec3 SUMI_INK = vec3(0.11, 0.10, 0.09);
const vec3 BAMBOO_GREEN = vec3(0.28, 0.42, 0.24);

float hairline(float d, float width) {
    return 1.0 - smoothstep(width * 0.5 - 0.5, width * 0.5 + 0.5, abs(d));
}

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

void main() {
    vec4 src = texture(tex, v_texcoord);
    vec3 col = src.rgb;
    vec2 uv = v_texcoord;
    vec2 res = vec2(textureSize(tex, 0));
    vec2 px = uv * res;

    // Warm handmade paper grade: cream lift, muted blacks, tea-tinted edges
    col = clamp(((col - 0.5) * 1.04) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.035, 0.990, 0.915) + vec3(0.014, 0.010, 0.004), 0.46);
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    col = mix(col, vec3(luma) * vec3(1.03, 0.99, 0.92), 0.10);

    // Kozo paper fibers: sparse horizontal & vertical luminous threads
    float fh = hash12(vec2(floor(px.y / 2.0), floor(px.x / 90.0)));
    float fv = hash12(vec2(floor(px.x / 2.0), floor(px.y / 70.0) + 17.0));
    float fiberH = step(0.985, fh) * step(0.35, fract(px.y / 2.0));
    float fiberV = step(0.988, fv) * step(0.35, fract(px.x / 2.0));
    col += SOBERANO_HIGHLIGHT * max(fiberH, fiberV) * 0.16;
    // soft tooth + fine grain
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.028);
    col *= 1.0 - 0.024 * step(0.5, fract(px.y / 4.0));

    // Soft rice-paper vignette with warm tea staining toward the edges
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.18);
    float vig = smoothstep(0.24, 0.98, length(cen));
    col *= 1.0 - vig * 0.12;
    col = mix(col, vec3(0.62, 0.48, 0.30), vig * 0.14);

    // Enso circle (brushed ink ring) upper right, with dry-brush breaks
    vec2 ensoC = vec2(0.775, 0.245);
    vec2 ep = vec2((uv.x - ensoC.x) * res.x / res.y, uv.y - ensoC.y);
    float er = length(ep);
    float eAng = atan(ep.y, ep.x);
    float brushWidth = 0.013 + 0.0045 * sin(eAng + 1.2) + 0.0015 * sin(eAng * 5.0);
    float ring = exp(-pow((er - 0.115) / brushWidth, 2.0));
    float dry = 0.72 + 0.28 * sin(eAng * 9.0 + sin(eAng * 3.0) * 1.6);
    float enso = ring * smoothstep(0.26, 0.66, dry);
    // leave the traditional opening gap on the lower-left of the circle
    float gap = smoothstep(0.22, 0.36, abs(sin((eAng + 2.35) * 0.5)));
    enso *= mix(0.10, 1.0, gap);
    col = mix(col, SUMI_INK, enso * 0.54);

    // Bamboo culms along the right edge (three stalks with nodes)
    float bam = 0.0;
    float node = 0.0;
    for (int i = 0; i < 3; i++) {
        float fi = float(i);
        float sx = res.x - 58.0 - fi * 30.0;
        float stalk = hairline(px.x - sx, 13.0 - fi * 2.0) * 0.36;
        float seg = abs(mod(px.y + fi * 47.0, 132.0) - 66.0);
        float nodeLine = hairline(seg - 58.0, 4.0) * step(abs(px.x - sx), 10.0);
        bam = max(bam, stalk);
        node = max(node, nodeLine);
    }
    col = mix(col, BAMBOO_GREEN, clamp(bam * 0.62, 0.0, 0.66));
    col = mix(col, SUMI_INK, clamp(node * 0.42, 0.0, 0.52));

    // Sumi scroll frame: outer bold rule + inner hairline + corner ticks
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    col = mix(col, SUMI_INK, hairline(edge - 16.0, 3.4) * 0.62);
    col = mix(col, SUMI_INK, hairline(edge - 27.0, 1.3) * 0.36);
    vec2 c = vec2(min(dl, dr), min(db, dt));
    float cornerH = hairline(c.y - 48.0, 2.4) * step(40.0, c.x) * step(c.x, 96.0);
    float cornerV = hairline(c.x - 48.0, 2.4) * step(40.0, c.y) * step(c.y, 96.0);
    col = mix(col, SUMI_INK, max(cornerH, cornerV) * 0.52);

    // Red hanko seal in the lower-left corner (square, carved strokes)
    vec2 hp = vec2(px.x - 78.0, (res.y - px.y) - 78.0);
    float inSeal = step(abs(hp.x), 26.0) * step(abs(hp.y), 26.0);
    float sealBorder = inSeal * max(max(hairline(abs(hp.x) - 26.0, 3.6), hairline(abs(hp.y) - 26.0, 3.6)), 0.0);
    float sealFill = inSeal * 0.42;
    float glyph = 0.0;
    glyph = max(glyph, hairline(hp.x + 9.0, 3.2) * step(abs(hp.y), 14.0));
    glyph = max(glyph, hairline(hp.y - 7.0, 3.2) * step(abs(hp.x), 13.0));
    glyph = max(glyph, hairline(hp.y + 8.0, 3.2) * step(abs(hp.x + 3.0), 9.0));
    col = mix(col, SOBERANO_ACCENT, clamp(sealFill + sealBorder * 0.85, 0.0, 0.74));
    col = mix(col, SOBERANO_HIGHLIGHT, glyph * 0.82);

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
