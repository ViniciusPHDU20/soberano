#version 300 es
// Retro CRT Terminal Shader — gentle glass curve, fine scanlines and soft vignette
precision highp float;
in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

// Very gentle CRT curve preserving screen corners & top/bottom bars
vec2 curve(vec2 uv) {
    uv = (uv - 0.5) * 2.0;
    uv *= 1.003;
    uv.x *= 1.0 + pow((abs(uv.y) / 22.0), 2.0);
    uv.y *= 1.0 + pow((abs(uv.x) / 18.0), 2.0);
    uv = (uv / 2.0) + 0.5;
    uv = uv * 0.998 + 0.001;
    return uv;
}

void main() {
    vec2 uv = curve(v_texcoord);

    // Soft bevel outside gentle CRT frame
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
        fragColor = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }

    // Subtle RGB phosphor subpixel shift
    float r = texture(tex, vec2(uv.x + 0.0003, uv.y)).r;
    float g = texture(tex, vec2(uv.x, uv.y)).g;
    float b = texture(tex, vec2(uv.x - 0.0003, uv.y)).b;
    vec3 col = vec3(r, g, b);

    // Fine horizontal scanlines (very light, keeps text crisp)
    float scanline = sin(uv.y * 920.0) * 0.010;
    col -= scanline;

    // Gentle corner vignette
    float vig = uv.x * (1.0 - uv.x) * uv.y * (1.0 - uv.y) * 18.0;
    col *= mix(0.95, 1.0, clamp(pow(vig, 0.10), 0.0, 1.0));

    // Slight CRT phosphor contrast
    col.r *= 1.004;
    col.g *= 1.010;

    fragColor = vec4(col, 1.0);
}
