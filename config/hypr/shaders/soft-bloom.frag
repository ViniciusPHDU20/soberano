#version 300 es
// Soft Bloom — Dreamy film bloom: wide multi-tap highlight glow, pastel bokeh
// orbs, cream edge halation and a gentle rose vignette.
// Static (no time uniform), so Hyprland only redraws on damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.94, 0.62, 0.68);
const vec3 SOBERANO_HIGHLIGHT = vec3(1.00, 0.93, 0.86);

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float softDisk(vec2 p, float r) {
    return smoothstep(r, r * 0.35, length(p));
}

void main() {
    vec2 uv = v_texcoord;
    vec4 base = texture(tex, uv);

    // Wide bloom: 16-tap ring blur around highlights
    vec3 blur = vec3(0.0);
    float weights = 0.0;
    for (int i = 0; i < 16; i++) {
        float a = float(i) * 0.39269908;
        float r = 0.0065 + 0.0045 * step(7.5, float(i));
        vec2 off = vec2(cos(a), sin(a)) * r;
        vec3 s = texture(tex, clamp(uv + off, 0.0, 1.0)).rgb;
        blur += s;
        weights += 1.0;
    }
    blur /= weights;

    // Highlight isolation: soft-knee threshold so mids get a veil, whites glow hard
    vec3 bloom = max(blur - 0.50, 0.0) * 1.05;
    vec3 col = 1.0 - (1.0 - base.rgb) * (1.0 - bloom * 0.36);

    // Pastel veil lifting the shadows toward warm rose-cream
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    col = mix(col, col * 0.95 + SOBERANO_HIGHLIGHT * 0.075 + SOBERANO_ACCENT * 0.025, 0.26);
    col += (1.0 - smoothstep(0.0, 0.62, luma)) * SOBERANO_ACCENT * 0.038;

    // Top-left sun wash + bottom-right rose rim light
    vec2 sunP = (uv - vec2(0.16, 0.10)) * vec2(0.85, 1.0);
    col += SOBERANO_HIGHLIGHT * exp(-length(sunP) * 3.4) * 0.11;
    vec2 rimP = (uv - vec2(0.88, 0.90)) * vec2(0.85, 1.0);
    col += SOBERANO_ACCENT * exp(-length(rimP) * 3.6) * 0.10;

    // Static bokeh orbs drifting across the frame (soft pastel discs)
    for (int i = 0; i < 9; i++) {
        float fi = float(i);
        vec2 c = vec2(hash12(vec2(fi, 1.7)), hash12(vec2(fi, 5.3)));
        c = mix(vec2(0.05), vec2(0.95), c);
        float rad = 0.035 + 0.055 * hash12(vec2(fi, 9.1));
        float d = length((uv - c) * vec2(1.0, 1.78) / rad);
        float orb = smoothstep(1.0, 0.55, d) * 0.55 + smoothstep(1.0, 0.92, d) * 0.45;
        float alpha = orb * (0.07 + 0.06 * hash12(vec2(fi, 2.9)));
        vec3 tint = mix(SOBERANO_HIGHLIGHT, SOBERANO_ACCENT, hash12(vec2(fi, 6.6)));
        col = mix(col, 1.0 - (1.0 - col) * (1.0 - tint), alpha);
    }

    // Cream edge halation + rose vignette
    vec2 res = vec2(textureSize(tex, 0));
    vec2 px = uv * res;
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    col += SOBERANO_HIGHLIGHT * exp(-edge / 46.0) * 0.14;
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.18);
    float vig = smoothstep(0.26, 0.96, length(cen));
    col *= 1.0 - vig * 0.14;
    col = mix(col, SOBERANO_ACCENT * 0.55, vig * 0.10);

    fragColor = vec4(clamp(col, 0.0, 1.0), base.a);
}
