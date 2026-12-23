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

    // Deep midnight-ocean grade + abyssal depth vignette
    col = mix(col, col * vec3(0.88, 0.98, 1.08) + vec3(0.0, 0.010, 0.026), 0.42);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    float vig = smoothstep(0.22, 0.92, length(cen));
    col *= 1.0 - vig * 0.22;

    // Organic bioluminescent caustics creeping in from the reef perimeter
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    float wave = sin(px.x * 0.034 + sin(px.y * 0.025) * 2.6)
               * sin(px.y * 0.030 + sin(px.x * 0.020) * 2.3);
    float caustic = smoothstep(0.22, 0.88, 0.5 + 0.5 * wave) * smoothstep(460.0, 30.0, edge);
    col += SOBERANO_ACCENT * caustic * 0.16;
    col += SOBERANO_HIGHLIGHT * caustic * smoothstep(0.55, 1.0, 0.5 + 0.5 * wave) * 0.12;

    // Corner bioluminescent halos with organic ripple
    vec2 c = vec2(min(dl, dr), min(db, dt));
    float cr = length(c);
    float halo = exp(-cr / 150.0);
    float ripple = 0.55 + 0.45 * sin(cr * 0.16 + (dl + dr) * 0.008);
    col += SOBERANO_ACCENT * halo * (0.14 + ripple * 0.10);
    col += SOBERANO_HIGHLIGHT * exp(-cr / 70.0) * 0.08;

    // Coral-reef rim: 2.6px accent rule + 1.3px inner highlight + 44px corner arcs
    col += SOBERANO_ACCENT * exp(-edge / 22.0) * 0.12;
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 10.0, 2.6) * 0.46);
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(edge - 17.0, 1.3) * 0.28);
    float arc = hairline(cr - 96.0, 2.2) * step(c.x, 100.0) * step(c.y, 100.0) * 0.42;
    col = mix(col, SOBERANO_HIGHLIGHT, arc);

    // Floating bioluminescent plankton + soft bottom reef haze
    float mote = step(0.9945, hash12(floor(px * 0.5)));
    col += SOBERANO_HIGHLIGHT * mote * 0.32;
    col += SOBERANO_ACCENT * pow(max(0.0, uv.y - 0.62) / 0.38, 2.4) * 0.10;

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
