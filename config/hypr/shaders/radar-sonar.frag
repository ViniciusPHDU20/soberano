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

    // Deep abyssal sonar scope grade + heavy edge vignette
    col = clamp(((col - 0.5) * 1.05) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(0.88, 1.01, 1.02) + vec3(0.0, 0.018, 0.022), 0.42);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    float vig = smoothstep(0.20, 0.92, length(cen));
    col *= 1.0 - vig * 0.24;
    col = mix(col, ABYSS, vig * 0.10);

    // PPI scope origin in the lower-right corner
    vec2 origin = vec2(res.x, res.y);
    vec2 sp = origin - px;
    float r = length(sp);
    float ang = atan(sp.x, sp.y);

    float rings = hairline(r - 150.0, 2.2) + hairline(r - 260.0, 2.4)
                + hairline(r - 380.0, 2.6) + hairline(r - 520.0, 2.8)
                + hairline(r - 680.0, 3.0);
    float sweep = smoothstep(0.42, 0.0, abs(ang - 0.88)) * exp(-r / 660.0);
    col += SOBERANO_ACCENT * sweep * 0.20;
    col = mix(col, SOBERANO_ACCENT, clamp(rings, 0.0, 1.0) * 0.40);
    col += SOBERANO_HIGHLIGHT * exp(-r / 32.0) * 0.20;

    // Bearing ticks on the rings (every 30 degrees)
    float deg = abs(mod(ang * 57.2958 + 15.0, 30.0) - 15.0);
    float tick = hairline(deg * 0.008, 0.012) * step(130.0, r) * step(r, 690.0);
    col = mix(col, SOBERANO_HIGHLIGHT, tick * 0.38);

    // Range arcs on the upper-left side (bathymetric scale)
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));

    // Fine rangefinder ticks along top/bottom horizontal borders
    float hTicks = 0.0;
    if (min(db, dt) >= 8.0 && min(db, dt) <= 22.0) {
        float m = abs(mod(px.x + 32.0, 64.0) - 32.0);
        hTicks = hairline(m, 2.0) * 0.42;
    }

    // Corner bearing L-reticles (48px arms + target pip)
    vec2 cDist = vec2(min(dl, dr), min(db, dt));
    float hArm = hairline(cDist.y - 26.0, 2.6) * step(22.0, cDist.x) * step(cDist.x, 72.0);
    float vArm = hairline(cDist.x - 26.0, 2.6) * step(22.0, cDist.y) * step(cDist.y, 72.0);
    float bracket = max(hArm, vArm) * 0.58;
    float pip = (1.0 - smoothstep(4.0, 6.0, length(cDist - vec2(26.0)))) * 0.58;

    // Centre axis compass hairlines at the 4 edge midpoints
    vec2 mid = res * 0.5;
    float cardinal = 0.0;
    if (edge >= 4.0 && edge <= 30.0) {
        cardinal = max(hairline(px.x - mid.x, 2.4) * step(edge, 30.0),
                       hairline(px.y - mid.y, 2.4) * step(edge, 30.0)) * 0.58;
    }

    // Outer scope frame
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 6.0, 2.4) * 0.34);
    col = mix(col, SOBERANO_ACCENT, clamp(bracket + hTicks + pip, 0.0, 0.72));
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(cardinal, 0.0, 0.66));
    col += SOBERANO_ACCENT * exp(-edge / 20.0) * 0.10;

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
