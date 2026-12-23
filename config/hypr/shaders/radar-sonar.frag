#version 300 es
// Radar Sonar — Bathymetric PPI scope: concentric rangefinder rings, static sweep
// sector, bearing ticks, corner L-reticles, cardinal compass hairlines and abyss.
// Static (no time uniform), redraws strictly on compositor damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.1255, 0.8902, 0.6980);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.4353, 1.0000, 0.9137);
const vec3 ABYSS = vec3(0.015, 0.090, 0.110);

float hairline(float d, float width) {
    return 1.0 - smoothstep(width * 0.5 - 0.5, width * 0.5 + 0.5, abs(d));
}

void main() {
    vec4 src = texture(tex, v_texcoord);
    vec3 col = src.rgb;
    vec2 uv = v_texcoord;
    vec2 res = vec2(textureSize(tex, 0));
    vec2 px = uv * res;

    // Soft abyssal sonar scope grade + gentle edge vignette
    col = clamp(((col - 0.5) * 1.03) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(0.94, 1.005, 1.01) + vec3(0.0, 0.008, 0.012), 0.24);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    float vig = smoothstep(0.20, 0.92, length(cen));
    col *= 1.0 - vig * 0.13;
    col = mix(col, ABYSS, vig * 0.05);

    // PPI scope origin in the lower-right corner
    vec2 origin = vec2(res.x, res.y);
    vec2 sp = origin - px;
    float r = length(sp);
    float ang = atan(sp.x, sp.y);

    float rings = hairline(r - 150.0, 1.8) + hairline(r - 260.0, 2.0)
                + hairline(r - 380.0, 2.2) + hairline(r - 520.0, 2.4)
                + hairline(r - 680.0, 2.6);
    float sweep = smoothstep(0.42, 0.0, abs(ang - 0.88)) * exp(-r / 660.0);
    col += SOBERANO_ACCENT * sweep * 0.045;
    col = mix(col, SOBERANO_ACCENT, clamp(rings, 0.0, 1.0) * 0.15);
    col += SOBERANO_HIGHLIGHT * exp(-r / 32.0) * 0.09;

    // Bearing ticks on the rings (every 30 degrees)
    float deg = abs(mod(ang * 57.2958 + 15.0, 30.0) - 15.0);
    float tick = hairline(deg * 0.008, 0.012) * step(130.0, r) * step(r, 690.0);
    col = mix(col, SOBERANO_HIGHLIGHT, tick * 0.20);

    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));

    // Fine rangefinder ticks along top/bottom horizontal borders
    float hTicks = 0.0;
    if (min(db, dt) >= 7.0 && min(db, dt) <= 16.0) {
        float m = abs(mod(px.x + 32.0, 64.0) - 32.0);
        hTicks = hairline(m, 1.6) * 0.26;
    }

    // Corner bearing L-reticles + target pip (smaller, fainter)
    vec2 cDist = vec2(min(dl, dr), min(db, dt));
    float hArm = hairline(cDist.y - 20.0, 2.0) * step(18.0, cDist.x) * step(cDist.x, 52.0);
    float vArm = hairline(cDist.x - 20.0, 2.0) * step(18.0, cDist.y) * step(cDist.y, 52.0);
    float bracket = max(hArm, vArm) * 0.26;
    float pip = (1.0 - smoothstep(3.0, 4.5, length(cDist - vec2(20.0)))) * 0.34;

    // Centre axis compass hairlines at the 4 edge midpoints
    vec2 mid = res * 0.5;
    float cardinal = 0.0;
    if (edge >= 4.0 && edge <= 22.0) {
        cardinal = max(hairline(px.x - mid.x, 1.8) * step(edge, 22.0),
                       hairline(px.y - mid.y, 1.8) * step(edge, 22.0)) * 0.36;
    }

    // Outer scope frame
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 4.0, 1.8) * 0.14);
    col = mix(col, SOBERANO_ACCENT, clamp(bracket + hTicks + pip, 0.0, 0.52));
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(cardinal, 0.0, 0.42));
    col += SOBERANO_ACCENT * exp(-edge / 14.0) * 0.05;

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
