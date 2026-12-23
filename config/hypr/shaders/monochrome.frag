#version 300 es
// Gentle Film Tone — soft desaturation, mild S-curve and cool selenium tint
precision highp float;
in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

void main() {
    vec4 pix = texture(tex, v_texcoord);

    // Rec. 709 perceptual luminance
    float luma = dot(pix.rgb, vec3(0.2126, 0.7152, 0.0722));

    // Mild filmic S-Curve contrast
    luma = clamp(((luma - 0.5) * 1.035) + 0.5, 0.0, 1.0);

    // Partial desaturation (keeps a hint of original color) + cool selenium tint
    vec3 tone = vec3(luma * 0.99, luma * 1.0, luma * 1.02);
    vec3 col = mix(pix.rgb, tone, 0.30);

    fragColor = vec4(col, pix.a);
}
