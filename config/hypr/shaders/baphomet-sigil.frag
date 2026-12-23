#version 300 es
// Baphomet Sigil — Hermetic grimoire page: obsidian-crimson grade, grand ritual
// circle with heptagram, rune bands on top/bottom, inlaid gold/crimson frame,
// corner diamond sigils and cardinal axis marks.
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

    // Obsidian-crimson grimoire grade + sulfur shadow lift
    col = clamp(((col - 0.5) * 1.07) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.045, 0.945, 0.935) + vec3(0.016, 0.002, 0.004), 0.46);
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    float shadow = pow(clamp(1.0 - luma, 0.0, 1.0), 3.2);
    col += shadow * vec3(0.026, 0.003, 0.007);
    col += pow(clamp(luma, 0.0, 1.0), 3.0) * SOBERANO_HIGHLIGHT * 0.05;

    // Heavy obsidian vignette with crimson bleed at the corners
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    float rC = length(cen);
    float vig = smoothstep(0.18, 0.90, rC);
    col *= 1.0 - vig * 0.26;
    col = mix(col, OBSIDIAN, vig * 0.18);
    col += EMBER * smoothstep(0.45, 1.0, rC) * 0.10;

    // Grand ritual circle in the centre: inscribed rings + heptagram + radial ticks
    vec2 mp = vec2((uv.x - 0.5) * res.x, (uv.y - 0.5) * res.y);
    float mr = length(mp);
    float R = 0.365 * res.y;
    float inCircle = smoothstep(R * 1.24, R * 1.16, mr);
    float ring1 = hairline(mr - R, 2.6) * 0.62;
    float ring2 = hairline(mr - R * 0.93, 1.6) * 0.46;
    float ring3 = hairline(mr - R * 0.52, 2.0) * 0.40;
    float ring4 = hairline(mr - R * 0.46, 1.2) * 0.28;
    // radial ticks between outer rings
    float ang = atan(mp.y, mp.x);
    float tickA = abs(mod(ang * 57.2958 + 2.5, 5.0) - 2.5);
    float ticks = hairline(tickA * 0.0174533 * R, 2.0) * step(R * 0.935, mr) * step(mr, R * 0.99) * 0.44;
    // heptagram: 7 vertices, step-3 stellation
    float star = 0.0;
    for (int i = 0; i < 7; i++) {
        float a1 = float(i) * 6.2831853 / 7.0 - 1.5707963;
        float a2 = float((i + 3) % 7) * 6.2831853 / 7.0 - 1.5707963;
        vec2 p1 = vec2(cos(a1), sin(a1)) * R * 0.92;
        vec2 p2 = vec2(cos(a2), sin(a2)) * R * 0.92;
        float d = segD(mp, p1, p2);
        star = max(star, hairline(d, 2.0) * 0.52);
    }
    // small diamonds at the 7 vertices
    float verts = 0.0;
    for (int i = 0; i < 7; i++) {
        float a1 = float(i) * 6.2831853 / 7.0 - 1.5707963;
        vec2 vp = mp - vec2(cos(a1), sin(a1)) * R * 0.92;
        float md = abs(vp.x) + abs(vp.y);
        verts = max(verts, hairline(md - 0.016 * res.y, 1.8) * 0.72);
    }
    // faint glow behind the circle so it sits in the page
    col += SOBERANO_ACCENT * exp(-pow((mr - R * 0.7) / (0.10 * res.y), 2.0)) * 0.10;
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(ring1 + ring2 + ring3 + ring4 + ticks + star + verts, 0.0, 0.86) * 0.52 * inCircle);
    col = mix(col, SOBERANO_ACCENT, clamp(star * 0.35 + ring3 * 0.4, 0.0, 0.6) * inCircle);

    // Rune bands along top and bottom (hash-blocked glyphs between double rules)
    float tb = min(px.y, res.y - px.y);
    float inBand = step(34.0, tb) * step(tb, 58.0);
    float cellX = floor(px.x / 26.0);
    float localX = mod(px.x, 26.0);
    float localY = mod(tb - 34.0, 24.0);
    float glyph = step(4.0, localX) * step(localX, 22.0) * step(4.0, localY) * step(localY, 20.0);
    float glyphOn = step(0.40, hash12(vec2(cellX, floor(tb / 24.0))));
    float glyphCut = step(0.42, hash12(vec2(floor(localX / 6.0), cellX + 3.0)));
    col = mix(col, SOBERANO_HIGHLIGHT, inBand * glyph * mix(glyphOn, 1.0 - glyphCut, 0.55) * 0.52);
    col = mix(col, SOBERANO_HIGHLIGHT, (hairline(tb - 34.0, 2.0) + hairline(tb - 58.0, 2.0)) * 0.58);
    col = mix(col, SOBERANO_ACCENT, (hairline(tb - 40.0, 1.2) + hairline(tb - 52.0, 1.2)) * 0.36);

    // Inlaid double frame: outer crimson 3px + gold 1.6px + inner gold hairline
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    col += SOBERANO_ACCENT * exp(-edge / 22.0) * 0.12;
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 9.0, 3.4) * 0.68);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(edge - 16.0, 1.8) * 0.58);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(edge - 24.0, 1.2) * 0.32);

    // Corner diamond sigils + Solomonic brackets
    vec2 c = vec2(min(dl, dr), min(db, dt));
    vec2 cq = c - vec2(70.0);
    float diamond = hairline((abs(cq.x) + abs(cq.y)) - 18.0, 2.6) * 0.72;
    float diamondIn = hairline((abs(cq.x) + abs(cq.y)) - 9.0, 2.0) * 0.62;
    float hArm = hairline(c.y - 44.0, 2.6) * step(38.0, c.x) * step(c.x, 128.0);
    float vArm = hairline(c.x - 44.0, 2.6) * step(38.0, c.y) * step(c.y, 128.0);
    float cornerGlow = exp(-length(c - vec2(70.0)) / 54.0);
    col += SOBERANO_ACCENT * cornerGlow * 0.14;
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(diamond + hArm + vArm, 0.0, 0.82));
    col = mix(col, SOBERANO_ACCENT, clamp(diamondIn, 0.0, 0.72));

    // Cardinal marks at edge midpoints + arcane embers
    vec2 mid = res * 0.5;
    float cardinal = 0.0;
    if (min(dl, dr) >= 16.0 && min(dl, dr) <= 24.0) {
        cardinal = max(cardinal, hairline(px.y - mid.y, 2.4) * step(abs(px.y - mid.y), 18.0));
    }
    if (min(db, dt) >= 16.0 && min(db, dt) <= 24.0) {
        cardinal = max(cardinal, hairline(px.x - mid.x, 2.4) * step(abs(px.x - mid.x), 18.0));
    }
    col = mix(col, SOBERANO_HIGHLIGHT, cardinal * 0.62);

    float mote = step(0.9965, hash12(floor(px * 0.5)));
    col += SOBERANO_HIGHLIGHT * mote * 0.30;
    col += vec3((hash12(floor(px * 0.75)) - 0.5) * 0.026);

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
