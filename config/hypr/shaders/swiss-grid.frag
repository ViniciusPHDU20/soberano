#version 300 es
// Swiss Grid — International Typographic Style proof sheet: 12-column modular
// grid, slim accent spine, folio rules, registration crosses and crop marks.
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

    // Gentle editorial proof grade: touch of contrast, faint warm paper cast
    col = clamp(((col - 0.5) * 1.035) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.006, 0.999, 0.990), 0.22);
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    col = mix(col, vec3(luma), 0.04);

    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));

    // 12-column modular grid + 6-row baseline grid (whisper thin)
    float colW = res.x / 12.0;
    float rowH = res.y / 6.0;
    float gx = hairline(mod(px.x + colW * 0.5, colW) - colW * 0.5, 1.4);
    float gy = hairline(mod(px.y + rowH * 0.5, rowH) - rowH * 0.5, 1.2);
    col = mix(col, SOBERANO_HIGHLIGHT, max(gx, gy) * 0.055);

    // Slim accent spine on the left margin + slim top rule
    float spine = step(px.x, 14.0);
    col = mix(col, SOBERANO_ACCENT, spine * 0.46);
    float topRule = step(px.y, 7.0);
    col = mix(col, SOBERANO_ACCENT, topRule * 0.46);

    // Column index blocks along the top band (very restrained)
    float blockZone = step(24.0, px.x) * step(px.y, 7.0);
    float colId = floor((px.x - 24.0) / ((res.x - 24.0) / 12.0));
    float blockW = (res.x - 24.0) / 12.0;
    float localX = mod(px.x - 24.0, blockW);
    float blockOn = step(0.42, hash12(vec2(colId, 3.0)));
    float blockGlyph = step(0.22, localX / blockW) * step(localX / blockW, 0.72);
    col = mix(col, SOBERANO_HIGHLIGHT, blockZone * blockOn * blockGlyph * 0.42);

    // Quiet accent corner slab in the lower-right (toned down)
    vec2 q = vec2(dr, db);
    float diag = q.x + q.y * 0.82;
    float slab = smoothstep(120.0, 112.0, diag) * step(q.x, 130.0) * step(q.y, 150.0);
    col = mix(col, SOBERANO_ACCENT, slab * 0.30);

    // Registration crosses at corners (thin, restrained) + outer crop ticks
    vec2 c = vec2(min(dl, dr), min(db, dt));
    vec2 reg = c - vec2(36.0);
    float regCross = max(hairline(reg.x, 1.6) * step(abs(reg.y), 12.0),
                         hairline(reg.y, 1.6) * step(abs(reg.x), 12.0));
    float regRing = hairline(length(reg) - 8.0, 1.4);
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(regCross + regRing * 0.7, 0.0, 0.7) * 0.42);

    // Crop marks: tiny corner ticks + edge centre ticks
    float crop = 0.0;
    if (c.x < 18.0 && c.y < 18.0) {
        if (c.x >= 6.0 && c.x <= 16.0) crop = max(crop, hairline(c.y - 6.0, 1.4));
        if (c.y >= 6.0 && c.y <= 16.0) crop = max(crop, hairline(c.x - 6.0, 1.4));
    }
    if (min(dt, db) >= 12.0 && min(dt, db) <= 20.0) {
        float m = abs(mod(px.x + 48.0, 96.0) - 48.0);
        crop = max(crop, hairline(m, 1.4) * 0.4);
    }
    col = mix(col, SOBERANO_HIGHLIGHT, crop * 0.34);

    // Bottom folio rule
    float folio = hairline(db - 14.0, 1.8) * step(32.0, px.x) * step(px.x, res.x - 24.0);
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(folio * 0.32, 0.0, 0.36));

    // Light paper vignette + fine grain
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.18);
    col *= 1.0 - smoothstep(0.34, 0.98, length(cen)) * 0.045;
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.012);

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
