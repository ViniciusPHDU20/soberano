#version 300 es
// Synthwave Tape — retro-futurist VHS sunset: banded neon sun over the horizon,
// perspective neon grid floor, scanlines, tracking wobble and magenta-amber grade.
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

    // Warm magenta/amber analog grade + twilight vignette
    col = clamp(((col - 0.5) * 1.06) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.06, 0.95, 1.03) + vec3(0.016, 0.0, 0.020), 0.42);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.18);
    float vig = smoothstep(0.20, 0.92, length(cen));
    col *= 1.0 - vig * 0.20;
    col = mix(col, NIGHT_DEEP, vig * 0.10);

    // Retro sun on the horizon: banded gradient disc centred at x=0.5, y=0.40
    float hy = 0.58;
    vec2 sunC = vec2(0.5, 0.40);
    vec2 sp = vec2((uv.x - sunC.x) * aspect, uv.y - sunC.y);
    float sunR = 0.285;
    float sr = length(sp);
    float inSun = smoothstep(sunR + 0.004, sunR - 0.004, sr);
    // vertical gradient: amber/yellow top -> magenta/pink base
    vec3 sunCol = mix(SOBERANO_HIGHLIGHT, SOBERANO_ACCENT, smoothstep(sunC.y - sunR * 0.2, sunC.y - sunR, uv.y));
    sunCol = mix(sunCol, SUN_CORE, smoothstep(sunC.y - sunR * 0.1, sunC.y - sunR, uv.y) * 0.65);
    // horizontal cut bands growing toward the base of the sun
    float bt = (uv.y - (sunC.y - sunR * 0.05)) / (sunR * 1.05);
    float bandGap = smoothstep(0.38, 0.52, fract(bt * 8.5));
    float bandCut = smoothstep(0.0, 0.45, bt);
    float sunMask = inSun * mix(1.0, bandGap, bandCut);
    col = mix(col, sunCol, sunMask * 0.86);
    // solar halo
    col += SOBERANO_ACCENT * exp(-max(sr - sunR, 0.0) * 9.0) * 0.14;
    col += SOBERANO_HIGHLIGHT * exp(-max(sr - sunR, 0.0) * 24.0) * 0.10;

    // Horizon glow line
    float hLine = hairline(px.y - res.y * hy, 3.0);
    col = mix(col, SOBERANO_HIGHLIGHT, hLine * 0.66);
    col += SOBERANO_ACCENT * exp(-abs(px.y - res.y * hy) / 24.0) * 0.12;

    // Perspective neon grid floor below the horizon (analytic per-pixel line width)
    if (uv.y > hy) {
        float depth = (uv.y - hy) / (1.0 - hy);       // 0 at horizon, 1 at bottom
        float z = 0.24 / (depth + 0.02);
        float cellZ = z * 4.5;
        float cellX = (uv.x - 0.5) * z * 7.0;
        float gzd = abs(fract(cellZ) - 0.5);
        float gxd = abs(fract(cellX) - 0.5);
        // width of one screen pixel expressed in cell units
        float fwZ = (0.24 * 4.5) / ((depth + 0.02) * (depth + 0.02)) * (1.0 / (res.y * (1.0 - hy)));
        float fwX = z * 7.0 / res.x;
        float lz = 1.0 - smoothstep(0.0, fwZ * 4.0, gzd);
        float lx = 1.0 - smoothstep(0.0, fwX * 4.0, gxd);
        float grid = max(lx, lz);
        float fade = smoothstep(0.02, 0.20, depth);
        vec3 gridCol = mix(SOBERANO_HIGHLIGHT, SOBERANO_ACCENT, smoothstep(0.15, 0.85, uv.x));
        col = mix(col, NIGHT_DEEP, fade * (0.36 + 0.18 * depth));
        col = mix(col, gridCol, grid * fade * 0.72);
        col += gridCol * grid * fade * 0.12;
    }

    // CRT scanlines + VHS tracking wobble + grain
    col *= 0.86 + 0.14 * smoothstep(0.0, 0.35, abs(fract(px.y / 3.0) - 0.5));
    float tracking = exp(-pow((uv.y - 0.80) / 0.020, 2.0));
    col += SOBERANO_HIGHLIGHT * tracking * 0.07;
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.028);

    // Rack bevel edges + corner chevrons
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    col += SOBERANO_ACCENT * exp(-edge / 18.0) * 0.12;
    col = mix(col, SOBERANO_ACCENT, (hairline(edge - 6.0, 2.6) + hairline(edge - 13.0, 1.2)) * 0.46);
    vec2 c = vec2(min(dl, dr), min(db, dt));
    float ch1 = hairline(c.y - 22.0, 2.6) * step(20.0, c.x) * step(c.x, 62.0);
    float ch2 = hairline(c.x - 22.0, 2.6) * step(20.0, c.y) * step(c.y, 62.0);
    col = mix(col, SOBERANO_HIGHLIGHT, max(ch1, ch2) * 0.56);

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
