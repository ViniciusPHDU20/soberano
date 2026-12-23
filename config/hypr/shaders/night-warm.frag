#version 300 es
// Night Warm — gentle warm evening filter (blue light reduction)
precision highp float;
in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

void main() {
    vec4 pix = texture(tex, v_texcoord);
    vec3 col = pix.rgb;

    // Soft warm shift (approx. 4600K feel) — keeps colors natural and text crisp
    vec3 warm = vec3(
        col.r * 1.02,
        col.g * 0.965,
        col.b * 0.88
    );

    // Subtle brightness compensation
    warm = clamp(warm * 1.015, 0.0, 1.0);

    fragColor = vec4(warm, pix.a);
}
