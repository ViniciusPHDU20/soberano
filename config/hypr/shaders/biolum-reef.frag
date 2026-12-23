#version 300 es
// Biolum Reef — Abyssal caustic halos, coral-rim glow and midnight-ocean depth.
// Static (no time uniform), redraws strictly on compositor damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.2196, 0.7412, 0.9725);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.7529, 0.5176, 0.9882);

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

    // Soft midnight-ocean grade + abyssal depth vignette (subtle)
    col = mix(col, col * vec3(0.93, 0.99, 1.045) + vec3(0.0, 0.006, 0.016), 0.26);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    float vig = smoothstep(0.22, 0.92, length(cen));
    col *= 1.0 - vig * 0.11;

    // Organic bioluminescent caustics hugging the reef perimeter only
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    float wave = sin(px.x * 0.034 + sin(px.y * 0.025) * 2.6)
               * sin(px.y * 0.030 + sin(px.x * 0.020) * 2.3);
    float caustic = smoothstep(0.30, 0.90, 0.5 + 0.5 * wave) * smoothstep(240.0, 20.0, edge);
    col += SOBERANO_ACCENT * caustic * 0.055;
    col += SOBERANO_HIGHLIGHT * caustic * smoothstep(0.60, 1.0, 0.5 + 0.5 * wave) * 0.045;

    // Corner bioluminescent halos with organic ripple
    vec2 c = vec2(min(dl, dr), min(db, dt));
    float cr = length(c);
    float halo = exp(-cr / 110.0);
    float ripple = 0.55 + 0.45 * sin(cr * 0.16 + (dl + dr) * 0.008);
    col += SOBERANO_ACCENT * halo * (0.045 + ripple * 0.035);
    col += SOBERANO_HIGHLIGHT * exp(-cr / 52.0) * 0.028;

    // Coral-reef rim: fine accent rule + hairline inner + corner arcs
    col += SOBERANO_ACCENT * exp(-edge / 14.0) * 0.045;
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 5.0, 1.8) * 0.24);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(edge - 9.0, 1.0) * 0.14);
    float arc = hairline(cr - 56.0, 1.6) * step(c.x, 60.0) * step(c.y, 60.0) * 0.22;
    col = mix(col, SOBERANO_HIGHLIGHT, arc);

    // Sparse bioluminescent plankton + faint bottom reef haze
    float mote = step(0.9975, hash12(floor(px * 0.5)));
    col += SOBERANO_HIGHLIGHT * mote * 0.16;
    col += SOBERANO_ACCENT * pow(max(0.0, uv.y - 0.72) / 0.28, 2.4) * 0.045;

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
