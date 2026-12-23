#version 300 es
// Soberano Store — acrylic-studio-clean (adaptive glass daylight, Matugen-driven)
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.00, 0.36, 0.46);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.93, 0.97, 0.99);

void main() {
    vec4 src = texture(tex, v_texcoord);
    vec2 uv = v_texcoord;
    float vig = 1.0 - smoothstep(0.42, 0.96, length(uv - 0.5)) * 0.045;
    vec3 col = src.rgb * vig;
    // Airy atrium lift: slight cool daylight wash near the top, teal-neutral mids.
    float lift = smoothstep(0.0, 0.55, 1.0 - uv.y) * 0.035;
    col = mix(col, col + SOBERANO_HIGHLIGHT * lift, 0.55);
    col = mix(col, col * vec3(0.995, 1.000, 1.004), 0.35);
    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
