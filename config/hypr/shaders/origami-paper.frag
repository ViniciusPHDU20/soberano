#version 300 es
// Origami Paper — Sculpted folded-corner paper flaps, crease highlights, warm matte
// washi stock and fine paper fiber grain.
// Static (no time uniform), redraws strictly on compositor damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.9059, 0.4353, 0.3176);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.9569, 0.6353, 0.3804);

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

    // Warm matte washi stock + soft paper vignette
    col = mix(col, col * vec3(1.030, 0.990, 0.930) + vec3(0.012, 0.008, 0.0), 0.36);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.18);
    col *= 1.0 - smoothstep(0.32, 0.96, length(cen)) * 0.16;

    // Tactile matte paper fiber grain + faint laid lines
    float grain = (hash12(floor(px)) - 0.5) * 0.040;
    col += vec3(grain);
    col *= 1.0 - 0.025 * step(0.5, fract(px.y / 4.0));

    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    vec2 cDist = vec2(min(dl, dr), min(db, dt));

    // Large 88px folded corners: facet shade + outer crease + inner crease
    float diag = cDist.x + cDist.y;
    float inFlap = 1.0 - smoothstep(84.0, 89.0, diag);
    float creaseLine = hairline(diag - 88.0, 2.6) * 0.68;
    float innerCrease = hairline(diag - 58.0, 1.6) * 0.42;
    float microCrease = hairline(diag - 34.0, 1.2) * 0.26;

    // Shaded paper facet (darker toward the corner tip) + lit lip along the crease
    float facetShade = smoothstep(10.0, 88.0, diag);
    col = mix(col, col * 0.80 + SOBERANO_ACCENT * 0.16, inFlap * (0.50 + facetShade * 0.22));
    col = mix(col, SOBERANO_ACCENT, clamp(creaseLine, 0.0, 0.74));
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(innerCrease + microCrease, 0.0, 0.52));

    // Outer paper edge frame + corner reinforcement triangles
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 8.0, 2.2) * 0.34);
    col += SOBERANO_HIGHLIGHT * exp(-edge / 22.0) * 0.08;

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
