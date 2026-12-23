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

void main() {
    vec2 uv = v_texcoord;
    vec4 base = texture(tex, uv);

    // Wide bloom: 16-tap ring blur around highlights
    vec3 blur = vec3(0.0);
    for (int i = 0; i < 16; i++) {
        float a = float(i) * 0.39269908;
        float r = 0.0065 + 0.0045 * step(7.5, float(i));
        vec2 off = vec2(cos(a), sin(a)) * r;
        blur += texture(tex, clamp(uv + off, 0.0, 1.0)).rgb;
    }
    blur /= 16.0;

    // Highlight isolation: soft-knee threshold so mids stay crisp, whites glow gently
    vec3 bloom = max(blur - 0.58, 0.0) * 0.80;
    vec3 col = 1.0 - (1.0 - base.rgb) * (1.0 - bloom * 0.18);

    // Delicate pastel veil toward warm rose-cream (very light)
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    col = mix(col, col * 0.985 + SOBERANO_HIGHLIGHT * 0.028 + SOBERANO_ACCENT * 0.008, 0.14);
    col += (1.0 - smoothstep(0.0, 0.62, luma)) * SOBERANO_ACCENT * 0.010;

    // Faint top-left sun wash + bottom-right rose rim light
    vec2 sunP = (uv - vec2(0.16, 0.10)) * vec2(0.85, 1.0);
    col += SOBERANO_HIGHLIGHT * exp(-length(sunP) * 3.4) * 0.035;
    vec2 rimP = (uv - vec2(0.88, 0.90)) * vec2(0.85, 1.0);
    col += SOBERANO_ACCENT * exp(-length(rimP) * 3.6) * 0.028;

    // Static bokeh orbs drifting across the frame (soft, very low alpha)
    for (int i = 0; i < 7; i++) {
        float fi = float(i);
        vec2 c = vec2(hash12(vec2(fi, 1.7)), hash12(vec2(fi, 5.3)));
        c = mix(vec2(0.06), vec2(0.94), c);
        float rad = 0.030 + 0.045 * hash12(vec2(fi, 9.1));
        float d = length((uv - c) * vec2(1.0, 1.78) / rad);
        float orb = smoothstep(1.0, 0.55, d) * 0.55 + smoothstep(1.0, 0.92, d) * 0.45;
        float alpha = orb * (0.022 + 0.018 * hash12(vec2(fi, 2.9)));
        vec3 tint = mix(SOBERANO_HIGHLIGHT, SOBERANO_ACCENT, hash12(vec2(fi, 6.6)));
        col = mix(col, 1.0 - (1.0 - col) * (1.0 - tint), alpha);
    }

    // Cream edge halation + rose vignette
    vec2 res = vec2(textureSize(tex, 0));
    vec2 px = uv * res;
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    col += SOBERANO_HIGHLIGHT * exp(-edge / 34.0) * 0.035;
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.18);
    float vig = smoothstep(0.26, 0.96, length(cen));
    col *= 1.0 - vig * 0.05;
    col = mix(col, SOBERANO_ACCENT * 0.55, vig * 0.025);

    fragColor = vec4(clamp(col, 0.0, 1.0), base.a);
}
