#version 300 es
// Portal C-137 — interdimensional portal edge: swirling emerald-cyan vortex
// entering from the right, light prismatic dispersion, whisper scanlines and a
// slim aperture diagnostics rail on the left.
// Static (no time uniform), so Hyprland only redraws on damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.28, 1.00, 0.14);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.00, 0.96, 0.82);
const vec3 PORTAL_DEEP = vec3(0.015, 0.095, 0.040);
const vec3 HAZARD_YELLOW = vec3(0.98, 0.82, 0.18);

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
    vec2 uv = v_texcoord;
    vec2 res = vec2(textureSize(tex, 0));
    vec2 px = uv * res;

    // Light prismatic dispersion near the edges (kept subtle so text stays crisp)
    vec2 centered = uv - vec2(0.5);
    float edgeMask = smoothstep(0.14, 0.44, dot(centered, centered));
    vec2 shift = centered * (0.0016 * edgeMask + 0.0005);
    float r = texture(tex, clamp(uv - shift, 0.0, 1.0)).r;
    vec3 base = texture(tex, uv).rgb;
    float b = texture(tex, clamp(uv + shift, 0.0, 1.0)).b;
    vec3 col = vec3(r, base.g, b);

    // Soft acid emerald shadow lift + green channel pop
    col = clamp(((col - 0.5) * 1.03) + 0.5, 0.0, 1.0);
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    float deepShadow = pow(clamp(1.0 - luma, 0.0, 1.0), 3.2);
    col += deepShadow * vec3(0.0, 0.011, 0.005);
    float greenDom = clamp(col.g - max(col.r, col.b), 0.0, 1.0);
    col += SOBERANO_ACCENT * greenDom * 0.08;

    // Portal vortex centered off-screen right: subtle swirling rings
    vec2 pc = vec2(1.10, 0.48);
    vec2 pp = (uv - pc) * vec2(res.x / res.y, 1.0);
    float pr = length(pp);
    float pa = atan(pp.y, pp.x);
    float wob = sin(pa * 7.0 + pr * 22.0) * 0.010 + sin(pa * 13.0 - pr * 14.0) * 0.006;
    float ringD = pr + wob;
    float ringPhase = ringD * 92.0;
    float ringLit = smoothstep(0.46, 0.84, 0.5 + 0.5 * sin(ringPhase));
    float portalField = smoothstep(0.86, 0.40, pr + wob * 2.0);
    float rings = portalField * (0.26 + 0.74 * ringLit);
    float swirl = portalField * smoothstep(0.40, 0.88, 0.5 + 0.5 * sin(pa * 3.0 + pr * 34.0));
    vec3 portalCol = mix(SOBERANO_ACCENT, SOBERANO_HIGHLIGHT, clamp(ringLit * 0.7 + swirl * 0.5, 0.0, 1.0));
    col = mix(col, PORTAL_DEEP, portalField * 0.035);
    col += portalCol * rings * 0.035;
    col += portalCol * swirl * 0.012;
    // faint bright boundary arc + phosphor halo
    float boundary = smoothstep(0.99, 0.88, pr + wob * 2.0) * smoothstep(0.76, 0.88, pr + wob * 2.0);
    col = mix(col, SOBERANO_HIGHLIGHT, boundary * 0.16);
    col += SOBERANO_ACCENT * exp(-abs(pr - 0.86) * 18.0) * 0.045;

    // Slim left diagnostics rail with small hazard caps and readout bars
    float railW = 26.0;
    float inRail = step(px.x, railW);
    col = mix(col, PORTAL_DEEP, inRail * 0.24);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(px.x - railW, 2.0) * 0.26);
    col = mix(col, SOBERANO_ACCENT, hairline(px.x - railW - 5.0, 1.0) * 0.22);

    float hzT = step(px.y, 14.0) * inRail;
    float hzB = step(res.y - px.y, 14.0) * inRail;
    float hz = max(hzT, hzB);
    float stripe = step(0.5, fract((px.x + px.y) / 10.0));
    col = mix(col, HAZARD_YELLOW, hz * 0.42);
    col = mix(col, PORTAL_DEEP, hz * stripe * 0.36);

    if (inRail > 0.5 && px.y > 20.0 && px.y < res.y - 20.0) {
        float cell = floor(px.y / 16.0);
        float localY = mod(px.y, 16.0);
        float barOn = step(0.30, hash12(vec2(cell, 4.0)));
        float barW = 4.0 + 14.0 * hash12(vec2(cell, 8.0));
        float seg = step(8.0, px.x) * step(px.x, 8.0 + barW)
                  * step(4.0, localY) * step(localY, 11.0) * barOn;
        col = mix(col, SOBERANO_ACCENT, seg * 0.40);
    }

    // Whisper scanlines + grain
    col *= 1.0 - 0.016 * step(0.5, fract(px.y / 4.0));
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.012);

    // Slim aperture frame + small corner chamfers
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    col += SOBERANO_ACCENT * exp(-edge / 14.0) * 0.045;
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 4.0, 2.0) * 0.20);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(edge - 9.0, 1.0) * 0.16);
    vec2 c = vec2(min(dl, dr), min(db, dt));
    float chamfer = c.x + c.y;
    float bracket = hairline(chamfer - 56.0, 2.4) * step(c.x, 60.0) * step(c.y, 60.0);
    float inner = hairline(chamfer - 46.0, 1.0) * step(c.x, 50.0) * step(c.y, 50.0);
    col = mix(col, SOBERANO_HIGHLIGHT, bracket * 0.22);
    col = mix(col, SOBERANO_ACCENT, inner * 0.20);

    // Gentle vignette
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    col *= 1.0 - smoothstep(0.26, 0.94, length(cen)) * 0.09;

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
