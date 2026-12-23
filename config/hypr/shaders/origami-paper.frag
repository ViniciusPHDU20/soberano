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
    col = mix(col, col * vec3(1.012, 0.997, 0.972) + vec3(0.005, 0.003, 0.0), 0.26);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.18);
    col *= 1.0 - smoothstep(0.32, 0.96, length(cen)) * 0.09;

    // Tactile matte paper fiber grain + faint laid lines
    float grain = (hash12(floor(px)) - 0.5) * 0.020;
    col += vec3(grain);
    col *= 1.0 - 0.012 * step(0.5, fract(px.y / 4.0));

    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    vec2 cDist = vec2(min(dl, dr), min(db, dt));

    // Folded corners: facet shade + outer crease + inner crease (restrained)
    float diag = cDist.x + cDist.y;
    float cornerSize = 64.0;
    float inFlap = 1.0 - smoothstep(cornerSize - 4.0, cornerSize, diag);
    float creaseLine = hairline(diag - cornerSize, 2.0) * 0.50;
    float innerCrease = hairline(diag - cornerSize * 0.64, 1.4) * 0.24;
    float microCrease = hairline(diag - cornerSize * 0.38, 1.0) * 0.12;

    // Shaded paper facet (darker toward the corner tip) + lit lip along the crease
    float facetShade = smoothstep(8.0, cornerSize, diag);
    col = mix(col, col * 0.90 + SOBERANO_ACCENT * 0.07, inFlap * (0.32 + facetShade * 0.10));
    col = mix(col, SOBERANO_ACCENT, clamp(creaseLine, 0.0, 0.44));
    col = mix(col, SOBERANO_HIGHLIGHT, clamp(innerCrease + microCrease, 0.0, 0.30));

    // Outer paper edge frame
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 5.0, 1.8) * 0.20);
    col += SOBERANO_HIGHLIGHT * exp(-edge / 16.0) * 0.04;

    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
