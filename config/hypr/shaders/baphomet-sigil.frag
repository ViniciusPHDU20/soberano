#version 300 es
// Baphomet Sigil — Hermetic grimoire page: obsidian-crimson grade, faint ritual
// circle with heptagram, slim rune bands, inlaid gold/crimson frame and corner
// diamond sigils.
// Static (no time uniform), so Hyprland only redraws on damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.84, 0.15, 0.20);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.90, 0.74, 0.34);
const vec3 OBSIDIAN = vec3(0.075, 0.020, 0.035);
const vec3 EMBER = vec3(0.60, 0.10, 0.12);

float hairline(float d, float width) {
    return 1.0 - smoothstep(width * 0.5 - 0.5, width * 0.5 + 0.5, abs(d));
}

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// distance to a line segment
float segD(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a, ba = b - a;
    float h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h);
}

void main() {
    vec4 src = texture(tex, v_texcoord);
    vec3 col = src.rgb;
    vec2 uv = v_texcoord;
    vec2 res = vec2(textureSize(tex, 0));
    vec2 px = uv * res;

    // Subtle obsidian-crimson grimoire grade + faint sulfur shadow lift
    col = clamp(((col - 0.5) * 1.03) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.020, 0.978, 0.972) + vec3(0.007, 0.001, 0.002), 0.28);
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    float shadow = pow(clamp(1.0 - luma, 0.0, 1.0), 3.2);
    col += shadow * vec3(0.012, 0.002, 0.004);
    col += pow(clamp(luma, 0.0, 1.0), 3.0) * SOBERANO_HIGHLIGHT * 0.024;

    // Gentle obsidian vignette with a touch of ember at the corners
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    float rC = length(cen);
    float vig = smoothstep(0.18, 0.90, rC);
    col *= 1.0 - vig * 0.08;
    col = mix(col, OBSIDIAN, vig * 0.07);
    col += EMBER * smoothstep(0.55, 1.0, rC) * 0.035;

    // Faint ritual circle in the centre (smaller and much softer)
    vec2 mp = vec2((uv.x - 0.5) * res.x, (uv.y - 0.5) * res.y);
    float mr = length(mp);
    float R = 0.24 * res.y;
    float inCircle = smoothstep(R * 1.22, R * 1.14, mr);
    float ring1 = hairline(mr - R, 2.0) * 0.44;
    float ring2 = hairline(mr - R * 0.93, 1.3) * 0.30;
    float ring3 = hairline(mr - R * 0.52, 1.6) * 0.24;
    float ring4 = hairline(mr - R * 0.46, 1.0) * 0.16;
    float ang = atan(mp.y, mp.x);
    float tickA = abs(mod(ang * 57.2958 + 2.5, 5.0) - 2.5);
    float ticks = hairline(tickA * 0.0174533 * R, 1.6) * step(R * 0.935, mr) * step(mr, R * 0.99) * 0.30;
    float star = 0.0;
    for (int i = 0; i < 7; i++) {
        float a1 = float(i) * 6.2831853 / 7.0 - 1.5707963;
        float a2 = float((i + 3) % 7) * 6.2831853 / 7.0 - 1.5707963;
        vec2 p1 = vec2(cos(a1), sin(a1)) * R * 0.92;
        vec2 p2 = vec2(cos(a2), sin(a2)) * R * 0.92;
        float d = segD(mp, p1, p2);
        star = max(star, hairline(d, 1.6) * 0.34);
    }
    float verts = 0.0;
    for (int i = 0; i < 7; i++) {
        float a1 = float(i) * 6.2831853 / 7.0 - 1.5707963;
        vec2 vp = mp - vec2(cos(a1), sin(a1)) * R * 0.92;
        float md = abs(vp.x) + abs(vp.y);
        verts = max(verts, hairline(md - 0.012 * res.y, 1.4) * 0.50);
    }
    col += SOBERANO_ACCENT * exp(-pow((mr - R * 0.7) / (0.10 * res.y), 2.0)) * 0.040;
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(ring1 + ring2 + ring3 + ring4 + ticks + star + verts, 0.0, 0.72) * 0.22 * inCircle);
    col = mix(col, SOBERANO_ACCENT, clamp(star * 0.35 + ring3 * 0.4, 0.0, 0.5) * inCircle);

    // Slim rune bands along top and bottom (small glyphs)
    float tb = min(px.y, res.y - px.y);
    float inBand = step(18.0, tb) * step(tb, 34.0);
    float cellX = floor(px.x / 20.0);
    float localX = mod(px.x, 20.0);
    float localY = mod(tb - 18.0, 16.0);
    float glyph = step(4.0, localX) * step(localX, 16.0) * step(3.0, localY) * step(localY, 13.0);
    float glyphOn = step(0.40, hash12(vec2(cellX, floor(tb / 16.0))));
    float glyphCut = step(0.42, hash12(vec2(floor(localX / 5.0), cellX + 3.0)));
    col = mix(col, SOBERANO_HIGHLIGHT, inBand * glyph * mix(glyphOn, 1.0 - glyphCut, 0.55) * 0.18);
    col = mix(col, SOBERANO_HIGHLIGHT, (hairline(tb - 18.0, 1.6) + hairline(tb - 34.0, 1.6)) * 0.22);
    col = mix(col, SOBERANO_ACCENT, (hairline(tb - 22.0, 1.0) + hairline(tb - 30.0, 1.0)) * 0.20);

    // Inlaid double frame (slimmer)
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    col += SOBERANO_ACCENT * exp(-edge / 14.0) * 0.045;
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 5.0, 2.4) * 0.30);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(edge - 10.0, 1.4) * 0.24);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(edge - 15.0, 1.0) * 0.16);

    // Small corner diamond sigils + brackets
    vec2 c = vec2(min(dl, dr), min(db, dt));
    vec2 cq = c - vec2(38.0);
    float diamond = hairline((abs(cq.x) + abs(cq.y)) - 11.0, 2.0) * 0.34;
    float diamondIn = hairline((abs(cq.x) + abs(cq.y)) - 5.5, 1.5) * 0.28;
    float hArm = hairline(c.y - 28.0, 2.0) * step(24.0, c.x) * step(c.x, 76.0);
    float vArm = hairline(c.x - 28.0, 2.0) * step(24.0, c.y) * step(c.y, 76.0);
    float cornerGlow = exp(-length(c - vec2(38.0)) / 40.0);
    col += SOBERANO_ACCENT * cornerGlow * 0.055;
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(diamond + hArm + vArm, 0.0, 0.70));
    col = mix(col, SOBERANO_ACCENT, clamp(diamondIn, 0.0, 0.56));

    // Small cardinal marks at edge midpoints
    vec2 mid = res * 0.5;
    float cardinal = 0.0;
    if (min(dl, dr) >= 9.0 && min(dl, dr) <= 15.0) {
        cardinal = max(cardinal, hairline(px.y - mid.y, 1.8) * step(abs(px.y - mid.y), 10.0));
    }
    if (min(db, dt) >= 9.0 && min(db, dt) <= 15.0) {
        cardinal = max(cardinal, hairline(px.x - mid.x, 1.8) * step(abs(px.x - mid.x), 10.0));
    }
    col = mix(col, SOBERANO_HIGHLIGHT, cardinal * 0.34);

    float mote = step(0.9980, hash12(floor(px * 0.5)));
    col += SOBERANO_HIGHLIGHT * mote * 0.14;
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.014);

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
