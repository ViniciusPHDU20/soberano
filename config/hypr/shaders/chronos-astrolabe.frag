#version 300 es
// Chronos Astrolabe — obsidian observatory: fine brass celestial quarter-arcs,
// engraved degree ticks, meridian grid, pivot bosses and corner rulers.
// Static (no time uniform), redraws strictly on compositor damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.8863, 0.7216, 0.4000);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.9600, 0.8700, 0.6800);

float hairline(float d, float width) {
    return 1.0 - smoothstep(width * 0.5 - 0.5, width * 0.5 + 0.5, abs(d));
}

void main() {
    vec4 src = texture(tex, v_texcoord);
    vec3 col = src.rgb;
    vec2 uv = v_texcoord;
    vec2 res = vec2(textureSize(tex, 0));
    vec2 px = uv * res;

    // Soft warm brass observatory grade + deep night-sky vignette
    col = clamp(((col - 0.5) * 1.03) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(1.03, 0.995, 0.945) + vec3(0.007, 0.003, 0.0), 0.24);
    vec2 centered = uv - 0.5;
    float vig = smoothstep(0.22, 0.92, length(centered * vec2(1.0, 1.2)));
    col *= 1.0 - vig * 0.11;

    // Astronomical meridian grid (faint brass coordinate arcs)
    float merX = hairline(mod(px.x + 120.0, 240.0) - 120.0, 1.2);
    float merY = hairline(mod(px.y + 90.0, 180.0) - 90.0, 1.2);
    col = mix(col, SOBERANO_ACCENT, max(merX, merY) * 0.035);

    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));

    // Fine engraved double brass rule along perimeter
    float outerRule = hairline(edge - 7.0, 2.0) * 0.44;
    float innerRule = hairline(edge - 12.0, 1.1) * 0.28;

    // Astrolabe celestial quarter-arcs radiating from all four corners
    vec2 cDist = vec2(min(dl, dr), min(db, dt));
    float rCorner = length(cDist);
    float arc1 = hairline(rCorner - 34.0, 2.0) * 0.40;
    float arc2 = hairline(rCorner - 58.0, 1.8) * 0.30;
    float arc3 = hairline(rCorner - 86.0, 2.2) * 0.44;
    float arc4 = hairline(rCorner - 114.0, 1.4) * 0.22;

    // Degree ticks between the corner arcs (15 degree steps)
    float ang = atan(cDist.y, cDist.x);
    float deg = abs(mod(ang * 57.2958 + 7.5, 15.0) - 7.5);
    float radial = hairline(deg * 0.012, 0.007) * step(58.0, rCorner) * step(rCorner, 86.0) * 0.32;
    float radial2 = hairline(deg * 0.012, 0.007) * step(86.0, rCorner) * step(rCorner, 114.0) * 0.18;

    float pivotDot = (1.0 - smoothstep(3.0, 5.0, length(cDist - vec2(16.0)))) * 0.48;
    float pivotRing = hairline(length(cDist - vec2(16.0)) - 9.0, 1.6) * 0.30;

    // Meridian degree ticks along left & right vertical edges
    float tick = 0.0;
    if (min(dl, dr) >= 9.0 && min(dl, dr) <= 17.0) {
        float m = abs(mod(px.y + 24.0, 48.0) - 24.0);
        tick = hairline(m, 1.6) * 0.28;
    }

    col = mix(col, SOBERANO_ACCENT, clamp(outerRule + arc1 + arc3 + tick, 0.0, 0.56));
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(innerRule + arc2 + arc4 + radial + radial2 + pivotDot + pivotRing, 0.0, 0.54));
    col += SOBERANO_ACCENT * exp(-edge / 14.0) * 0.045;

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
