#version 300 es
// Eclipse Corona — total solar eclipse: small black umbral disc with blazing
// diamond ring and soft radial coronal streamers in the upper sky, crimson-amber
// sky wash, slim tactical reticles and archival scanlines.
// Static (no time uniform), so Hyprland only redraws on damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(1.00, 0.34, 0.30);
const vec3 SOBERANO_HIGHLIGHT = vec3(1.00, 0.80, 0.44);
const vec3 UMBRA_BLACK = vec3(0.020, 0.016, 0.030);
const vec3 CORONA_WHITE = vec3(1.00, 0.95, 0.84);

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

    // Subtle eclipse grade: warm-crimson shadows, amber highlights
    col = clamp(((col - 0.5) * 1.04) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.025, 0.988, 0.972) + vec3(0.008, 0.001, 0.002), 0.28);
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    float shadow = pow(clamp(1.0 - luma, 0.0, 1.0), 3.0);
    col += shadow * vec3(0.016, 0.003, 0.004);

    // Small eclipse placed off-centre in the upper sky
    vec2 mp = (uv - vec2(0.80, 0.22)) * vec2(res.x / res.y, 1.0);
    float mr = length(mp);
    float R = 0.085;
    float ang = atan(mp.y, mp.x);

    float skyDim = smoothstep(0.60, 0.08, mr) * 0.10;
    col *= 1.0 - skyDim;

    // Coronal streamers: radial rays modulated by angle and distance (delicate)
    float rayPat = 0.45
        + 0.30 * sin(ang * 9.0 + sin(ang * 3.0) * 1.7)
        + 0.18 * sin(ang * 17.0 - 0.6)
        + 0.10 * sin(ang * 31.0 + 2.1);
    rayPat = clamp(rayPat, 0.0, 1.4);
    float coronaFall = exp(-max(mr - R, 0.0) * 11.0) * step(R * 0.86, mr);
    vec3 coronaCol = mix(SOBERANO_HIGHLIGHT, SOBERANO_ACCENT, smoothstep(R * 1.05, R * 2.4, mr));
    col += coronaCol * coronaFall * (0.085 + rayPat * 0.14);
    col += CORONA_WHITE * exp(-max(mr - R, 0.0) * 34.0) * 0.10;

    // Diamond-ring Baily beads on the limb (small bright points)
    float beads = 0.0;
    for (int i = 0; i < 6; i++) {
        float fi = float(i);
        float ba = fi * 1.047 + 0.35 + hash12(vec2(fi, 3.0)) * 0.4;
        vec2 bp = mp - vec2(cos(ba), sin(ba)) * R * 1.01;
        float rad = 0.006 + 0.007 * hash12(vec2(fi, 7.0));
        beads += exp(-dot(bp, bp) / (rad * rad)) * 0.34;
    }
    col += CORONA_WHITE * beads * 0.7;

    // Black umbral disc with soft coronal rim
    float disc = smoothstep(R + 0.003, R - 0.003, mr);
    col = mix(col, UMBRA_BLACK, disc * 0.86);
    float mrPx = mr * res.y;
    float RPx = R * res.y;
    col = mix(col, CORONA_WHITE, hairline(mrPx - RPx, 2.0) * 0.44);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(mrPx - RPx * 1.10, 1.2) * 0.20);

    // Ember clouds along the outer edges
    col += SOBERANO_ACCENT * smoothstep(0.50, 1.0, mr) * 0.045;

    // Slim tactical corner reticles + scanlines
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    vec2 c = vec2(min(dl, dr), min(db, dt));
    float hArm = hairline(c.y - 20.0, 2.2) * step(18.0, c.x) * step(c.x, 58.0);
    float vArm = hairline(c.x - 20.0, 2.2) * step(18.0, c.y) * step(c.y, 58.0);
    float innerH = hairline(c.y - 26.0, 1.0) * step(24.0, c.x) * step(c.x, 44.0);
    float innerV = hairline(c.x - 26.0, 1.0) * step(24.0, c.y) * step(c.y, 44.0);
    col = mix(col, SOBERANO_HIGHLIGHT, max(hArm, vArm) * 0.34);
    col = mix(col, SOBERANO_ACCENT, max(innerH, innerV) * 0.20);

    // Corner measurement arcs (solar elevation graticule)
    float arc1 = hairline(length(c) - 74.0, 1.6) * step(c.x, 78.0) * step(c.y, 78.0);
    float deg = abs(mod(atan(c.y, c.x) * 57.2958 + 7.5, 15.0) - 7.5);
    float arcTicks = hairline(deg * 0.012, 0.007) * step(74.0, length(c)) * step(length(c), 88.0);
    col = mix(col, SOBERANO_ACCENT, clamp(arc1 * 0.22 + arcTicks * 0.22, 0.0, 0.40));

    // Slim top/bottom instrument scale rails
    float rails = hairline(px.y - 8.0, 1.8) + hairline(res.y - px.y - 8.0, 1.8);
    col = mix(col, SOBERANO_ACCENT, rails * 0.24);
    if (px.y >= 10.0 && px.y <= 20.0) {
        float m = abs(mod(px.x + 48.0, 96.0) - 48.0);
        col = mix(col, SOBERANO_HIGHLIGHT, hairline(m, 1.6) * 0.22);
    }

    // Whisper scanlines + grain + edge glow
    col *= 1.0 - 0.016 * step(0.5, fract(px.y / 4.0));
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.014);
    col += SOBERANO_ACCENT * exp(-edge / 18.0) * 0.055;
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 5.0, 2.0) * 0.22);

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
