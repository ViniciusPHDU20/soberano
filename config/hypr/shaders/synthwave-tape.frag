#version 300 es
// Synthwave Tape — retro-futurist VHS sunset: small banded neon sun on the
// horizon, faint perspective grid floor, scanlines, tracking wobble and subtle
// magenta-amber grade.
// Static (no time uniform), so Hyprland only redraws on damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.9608, 0.6196, 0.0431);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.8510, 0.2745, 0.9373);
const vec3 SUN_CORE = vec3(1.00, 0.90, 0.58);
const vec3 NIGHT_DEEP = vec3(0.045, 0.020, 0.080);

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
    float aspect = res.x / res.y;

    // Gentle warm magenta/amber analog grade + soft twilight vignette
    col = clamp(((col - 0.5) * 1.03) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.02, 0.992, 1.01) + vec3(0.003, 0.0, 0.004), 0.18);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.18);
    float vig = smoothstep(0.20, 0.92, length(cen));
    col *= 1.0 - vig * 0.07;
    col = mix(col, NIGHT_DEEP, vig * 0.04);

    // Small retro sun just above the horizon (subtle motif, no content blocking)
    float hy = 0.68;
    vec2 sunC = vec2(0.80, 0.50);
    vec2 sp = vec2((uv.x - sunC.x) * aspect, uv.y - sunC.y);
    float sunR = 0.135;
    float sr = length(sp);
    float inSun = smoothstep(sunR + 0.004, sunR - 0.004, sr);
    vec3 sunCol = mix(SOBERANO_HIGHLIGHT, SOBERANO_ACCENT, smoothstep(sunC.y - sunR * 0.2, sunC.y - sunR, uv.y));
    sunCol = mix(sunCol, SUN_CORE, smoothstep(sunC.y - sunR * 0.1, sunC.y - sunR, uv.y) * 0.55);
    float bt = (uv.y - (sunC.y - sunR * 0.05)) / (sunR * 1.05);
    float bandGap = smoothstep(0.38, 0.52, fract(bt * 7.5));
    float bandCut = smoothstep(0.0, 0.45, bt);
    float sunMask = inSun * mix(1.0, bandGap, bandCut);
    col = mix(col, sunCol, sunMask * 0.34);
    // faint solar halo
    col += SOBERANO_ACCENT * exp(-max(sr - sunR, 0.0) * 14.0) * 0.030;
    col += SOBERANO_HIGHLIGHT * exp(-max(sr - sunR, 0.0) * 30.0) * 0.020;

    // Whisper horizon glow line
    float hLine = hairline(px.y - res.y * hy, 2.0);
    col = mix(col, SOBERANO_HIGHLIGHT, hLine * 0.22);
    col += SOBERANO_ACCENT * exp(-abs(px.y - res.y * hy) / 18.0) * 0.030;

    // Faint perspective neon grid floor below the horizon (analytic pixel width)
    if (uv.y > hy) {
        float depth = (uv.y - hy) / (1.0 - hy);
        float z = 0.24 / (depth + 0.02);
        float cellZ = z * 4.5;
        float cellX = (uv.x - 0.5) * z * 7.0;
        float gzd = abs(fract(cellZ) - 0.5);
        float gxd = abs(fract(cellX) - 0.5);
        float fwZ = (0.24 * 4.5) / ((depth + 0.02) * (depth + 0.02)) * (1.0 / (res.y * (1.0 - hy)));
        float fwX = z * 7.0 / res.x;
        float lz = 1.0 - smoothstep(0.0, fwZ * 3.4, gzd);
        float lx = 1.0 - smoothstep(0.0, fwX * 3.4, gxd);
        float grid = max(lx, lz);
        float fade = smoothstep(0.02, 0.20, depth);
        vec3 gridCol = mix(SOBERANO_HIGHLIGHT, SOBERANO_ACCENT, smoothstep(0.15, 0.85, uv.x));
        col = mix(col, NIGHT_DEEP, fade * (0.05 + 0.03 * depth));
        col = mix(col, gridCol, grid * fade * 0.16);
        col += gridCol * grid * fade * 0.02;
    }

    // CRT scanlines + faint VHS tracking band + grain
    col *= 1.0 - 0.032 * step(0.5, fract(px.y / 3.0));
    float tracking = exp(-pow((uv.y - 0.80) / 0.020, 2.0));
    col += SOBERANO_HIGHLIGHT * tracking * 0.014;
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.014);

    // Thin rack bevel edges + small corner chevrons
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    col += SOBERANO_ACCENT * exp(-edge / 14.0) * 0.03;
    col = mix(col, SOBERANO_ACCENT, (hairline(edge - 4.0, 2.0) + hairline(edge - 9.0, 1.0)) * 0.16);
    vec2 c = vec2(min(dl, dr), min(db, dt));
    float ch1 = hairline(c.y - 16.0, 2.0) * step(14.0, c.x) * step(c.x, 46.0);
    float ch2 = hairline(c.x - 16.0, 2.0) * step(14.0, c.y) * step(c.y, 46.0);
    col = mix(col, SOBERANO_HIGHLIGHT, max(ch1, ch2) * 0.20);

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
