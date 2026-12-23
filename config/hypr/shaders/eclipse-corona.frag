#version 300 es
// Eclipse Corona — total solar eclipse: black umbral disc with blazing diamond
// ring, radial coronal streamers, crimson-amber sky wash, tactical corner
// reticles and archival scanlines.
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

    // Filmic eclipse grade: crimson-amber shadow curve, warm highlights
    col = clamp(((col - 0.5) * 1.08) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.055, 0.955, 0.925) + vec3(0.020, 0.002, 0.004), 0.46);
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    float shadow = pow(clamp(1.0 - luma, 0.0, 1.0), 3.0);
    col += shadow * vec3(0.050, 0.006, 0.008);

    // Sky darkening around the eclipse + crimson horizon wash
    vec2 mp = (uv - vec2(0.5, 0.44)) * vec2(res.x / res.y, 1.0);
    float mr = length(mp);
    float R = 0.155;
    float ang = atan(mp.y, mp.x);

    float skyDim = smoothstep(0.75, 0.10, mr) * 0.26;
    col *= 1.0 - skyDim;

    // Coronal streamers: radial rays modulated by angle and distance
    float rayPat = 0.45
        + 0.30 * sin(ang * 9.0 + sin(ang * 3.0) * 1.7)
        + 0.18 * sin(ang * 17.0 - 0.6)
        + 0.10 * sin(ang * 31.0 + 2.1);
    rayPat = clamp(rayPat, 0.0, 1.4);
    float coronaFall = exp(-max(mr - R, 0.0) * 8.2) * step(R * 0.86, mr);
    vec3 coronaCol = mix(SOBERANO_HIGHLIGHT, SOBERANO_ACCENT, smoothstep(R * 1.05, R * 2.4, mr));
    col += coronaCol * coronaFall * (0.26 + rayPat * 0.46);
    col += CORONA_WHITE * exp(-max(mr - R, 0.0) * 26.0) * 0.34;

    // Diamond-ring Baily beads on the limb (bright points)
    float beads = 0.0;
    for (int i = 0; i < 7; i++) {
        float fi = float(i);
        float ba = fi * 0.8976 + 0.35 + hash12(vec2(fi, 3.0)) * 0.5;
        vec2 bp = mp - vec2(cos(ba), sin(ba)) * R * 1.01;
        float rad = 0.010 + 0.012 * hash12(vec2(fi, 7.0));
        beads += exp(-dot(bp, bp) / (rad * rad)) * 0.62;
    }
    col += CORONA_WHITE * beads;

    // Black umbral disc occluding the sun, with soft coronal rim
    float mrPx = mr * res.y;
    float RPx = R * res.y;
    float disc = smoothstep(R + 0.004, R - 0.004, mr);
    col = mix(col, UMBRA_BLACK, disc * 0.94);
    col = mix(col, CORONA_WHITE, hairline(mrPx - RPx, 2.6) * 0.72);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(mrPx - RPx * 1.10, 1.6) * 0.36);

    // Ember clouds / eclipse glow sweeping the outer edges
    col += SOBERANO_ACCENT * smoothstep(0.42, 0.95, mr) * 0.14;

    // Tactical corner reticles + scanlines (observatory instrument look)
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    vec2 c = vec2(min(dl, dr), min(db, dt));
    float hArm = hairline(c.y - 30.0, 3.0) * step(26.0, c.x) * step(c.x, 92.0);
    float vArm = hairline(c.x - 30.0, 3.0) * step(26.0, c.y) * step(c.y, 92.0);
    float innerH = hairline(c.y - 39.0, 1.3) * step(35.0, c.x) * step(c.x, 72.0);
    float innerV = hairline(c.x - 39.0, 1.3) * step(35.0, c.y) * step(c.y, 72.0);
    col = mix(col, SOBERANO_HIGHLIGHT, max(hArm, vArm) * 0.64);
    col = mix(col, SOBERANO_ACCENT, max(innerH, innerV) * 0.40);

    // Corner measurement arcs (solar elevation graticule)
    float arc1 = hairline(length(c) - 118.0, 2.0) * step(c.x, 122.0) * step(c.y, 122.0);
    float deg = abs(mod(atan(c.y, c.x) * 57.2958 + 7.5, 15.0) - 7.5);
    float arcTicks = hairline(deg * 0.012, 0.007) * step(118.0, length(c)) * step(length(c), 138.0);
    col = mix(col, SOBERANO_ACCENT, clamp(arc1 * 0.40 + arcTicks * 0.42, 0.0, 0.62));

    // Top/bottom instrument scale rails
    float rails = hairline(px.y - 12.0, 2.2) + hairline(res.y - px.y - 12.0, 2.2);
    col = mix(col, SOBERANO_ACCENT, rails * 0.44);
    if (px.y >= 16.0 && px.y <= 30.0) {
        float m = abs(mod(px.x + 48.0, 96.0) - 48.0);
        col = mix(col, SOBERANO_HIGHLIGHT, hairline(m, 2.0) * 0.42);
    }

    // Scanlines + film grain + outer ember glow
    col *= 1.0 - 0.036 * step(0.5, fract(px.y / 4.0));
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.032);
    col += SOBERANO_ACCENT * exp(-edge / 26.0) * 0.13;
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 8.0, 2.6) * 0.44);

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
