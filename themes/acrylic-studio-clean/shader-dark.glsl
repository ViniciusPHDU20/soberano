#version 300 es
// Soberano Store — acrylic-studio-clean (dark variant: obsidian glass, Matugen-driven)
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.50, 0.83, 0.86);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.55, 0.90, 0.95);

void main() {
    vec4 src = texture(tex, v_texcoord);
    vec2 uv = v_texcoord;
    float vig = 1.0 - smoothstep(0.34, 0.96, length(uv - 0.5)) * 0.20;
    vec3 col = src.rgb * vig;
    // Midnight acrylic: cool top sheen plus luminous teal rims on dark glass.
    float topSheen = smoothstep(0.08, 0.92, 1.0 - uv.y) * 0.018;
    col += SOBERANO_HIGHLIGHT * topSheen;
    float lum = dot(col, vec3(0.2126, 0.7152, 0.0722));
    float rim = smoothstep(0.30, 0.78, lum);
    col += SOBERANO_ACCENT * rim * 0.045;
    col = mix(col, col * vec3(0.975, 1.0, 1.012), 0.35);
    fragColor = vec4(clamp(col, 0.0, 1.0), src.a);
}
