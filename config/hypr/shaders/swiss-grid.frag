#version 300 es
// Swiss Grid — International Typographic Style proof sheet: 12-column modular
// grid, heavy accent pillar, folio bars, registration crosses and crop marks.
// Static (no time uniform), so Hyprland only redraws on damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.86, 0.16, 0.12);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.96, 0.95, 0.92);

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

    // Editorial proof grade: crisp contrast, slightly warm paper whites
    col = clamp(((col - 0.5) * 1.06) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.010, 0.998, 0.980), 0.34);
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    col = mix(col, vec3(luma), 0.08);

    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));

    // 12-column modular grid + 6-row baseline grid
    float colW = res.x / 12.0;
    float rowH = res.y / 6.0;
    float gx = hairline(mod(px.x + colW * 0.5, colW) - colW * 0.5, 1.6);
    float gy = hairline(mod(px.y + rowH * 0.5, rowH) - rowH * 0.5, 1.4);
    col = mix(col, SOBERANO_HIGHLIGHT, max(gx, gy) * 0.16);

    // Heavy red pillar on the left margin (editorial spine) + black top rule
    float spine = step(px.x, 44.0);
    col = mix(col, SOBERANO_ACCENT, spine * 0.74);
    col = mix(col, SOBERANO_HIGHLIGHT, step(px.x, 44.0) * hairline(px.x - 30.0, 2.0) * 0.55);
    float topRule = step(px.y, 18.0);
    col = mix(col, SOBERANO_ACCENT, topRule * 0.82);

    // Column index blocks along the top band (staggered Swiss typographic rhythm)
    float blockZone = step(44.0, px.x) * step(px.y, 18.0);
    float colId = floor((px.x - 44.0) / ((res.x - 44.0) / 12.0));
    float blockW = (res.x - 44.0) / 12.0;
    float localX = mod(px.x - 44.0, blockW);
    float blockOn = step(0.42, hash12(vec2(colId, 3.0)));
    float blockGlyph = step(0.22, localX / blockW) * step(localX / blockW, 0.72);
    col = mix(col, SOBERANO_HIGHLIGHT, blockZone * blockOn * blockGlyph * 0.72);

    // Oversized diagonal accent slab in the lower-right corner (Bauhaus geometry)
    vec2 q = vec2(dr, db);
    float diag = q.x + q.y * 0.82;
    float slab = smoothstep(210.0, 196.0, diag) * step(q.x, 224.0) * step(q.y, 260.0);
    col = mix(col, SOBERANO_ACCENT, slab * 0.78);
    float slabEdge = hairline(diag - 196.0, 4.0) * step(q.x, 224.0) * step(q.y, 260.0);
    col = mix(col, SOBERANO_HIGHLIGHT, slabEdge * 0.70);

    // Large registration crosses at all four corners (inside the margins)
    vec2 c = vec2(min(dl, dr), min(db, dt));
    vec2 reg = c - vec2(72.0);
    float regCross = max(hairline(reg.x, 2.4) * step(abs(reg.y), 24.0),
                         hairline(reg.y, 2.4) * step(abs(reg.x), 24.0));
    float regRing = hairline(length(reg) - 14.0, 2.0);
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(regCross + regRing * 0.8, 0.0, 0.85) * 0.78);

    // Crop marks: corner ticks + edge centre ticks
    float crop = 0.0;
    if (c.x < 30.0 && c.y < 30.0) {
        if (c.x >= 8.0 && c.x <= 26.0) crop = max(crop, hairline(c.y - 8.0, 2.0));
        if (c.y >= 8.0 && c.y <= 26.0) crop = max(crop, hairline(c.x - 8.0, 2.0));
    }
    vec2 mid = res * 0.5;
    if (min(dt, db) >= 22.0 && min(dt, db) <= 40.0) {
        float m = abs(mod(px.x + 48.0, 96.0) - 48.0);
        crop = max(crop, hairline(m, 2.0) * 0.5);
    }
    if (min(dl, dr) >= 22.0 && min(dl, dr) <= 40.0) {
        float m = abs(mod(px.y + 48.0, 96.0) - 48.0);
        crop = max(crop, hairline(m, 2.0) * 0.5);
    }
    col = mix(col, SOBERANO_HIGHLIGHT, crop * 0.62);

    // Bottom folio rules
    float folio = hairline(db - 34.0, 2.6) * step(60.0, px.x) * step(px.x, res.x - 34.0)
                + hairline(db - 42.0, 1.2) * step(60.0, px.x) * step(px.x, res.x - 34.0);
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(folio * 0.55, 0.0, 0.60));

    // Light paper vignette + grain
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.18);
    col *= 1.0 - smoothstep(0.34, 0.98, length(cen)) * 0.08;
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.020);

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
