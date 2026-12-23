#version 300 es
// Frost Lens — glacial optical glass: cool sapphire grade, light corner prism
// dispersion, delicate crystalline frost ferns in the corners, icy mist at the
// perimeter and slim ice frame.
// Static (no time uniform), so Hyprland only redraws on damage (0% idle GPU).
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3 SOBERANO_ACCENT = vec3(0.52, 0.78, 1.00);
const vec3 SOBERANO_HIGHLIGHT = vec3(0.90, 0.96, 1.00);
const vec3 ICE_BLUE = vec3(0.66, 0.86, 1.00);
const vec3 FROST_DEEP = vec3(0.05, 0.12, 0.22);

float hairline(float d, float width) {
    return 1.0 - smoothstep(width * 0.5 - 0.5, width * 0.5 + 0.5, abs(d));
}

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

void main() {
    vec2 uv = v_texcoord;
    vec2 res = vec2(textureSize(tex, 0));
    vec2 px = uv * res;

    // Light prismatic dispersion toward the peripheral lens curve
    vec2 center = uv - vec2(0.5);
    float dist = length(center);
    float disp = pow(clamp(dist * 1.42, 0.0, 1.0), 2.8) * 0.0022;
    float r = texture(tex, v_texcoord - center * disp).r;
    vec3 mid = texture(tex, v_texcoord).rgb;
    float b = texture(tex, v_texcoord + center * disp * 1.25).b;
    vec3 col = vec3(r, mid.g, b);

    // Soft cold glacial glass grade + sapphire shadow depth
    col = clamp(((col - 0.5) * 1.03) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(0.965, 0.995, 1.035) + vec3(0.0, 0.006, 0.014), 0.26);
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    float shadow = pow(clamp(1.0 - luma, 0.0, 1.0), 3.0);
    col += shadow * vec3(0.0, 0.008, 0.020);

    // Delicate frozen mist hugging the perimeter
    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));
    float mist = exp(-edge / 80.0);
    float mistWave = 0.65 + 0.35 * sin(px.x * 0.018 + sin(px.y * 0.014) * 2.2);
    col = mix(col, ICE_BLUE, mist * mistWave * 0.10);
    col += SOBERANO_HIGHLIGHT * exp(-edge / 22.0) * 0.055;

    // Crystalline frost ferns in the four corners (thin, delicate needles)
    vec2 c = vec2(min(dl, dr), min(db, dt));
    float cr = length(c);
    float ca = atan(c.y, c.x);
    float fernMask = smoothstep(180.0, 24.0, cr);
    float needles = 0.0;
    for (int i = 0; i < 8; i++) {
        float fi = float(i);
        float a0 = fi * 0.785398 + 0.18;
        float da = abs(mod(ca - a0 + 3.14159, 6.28318) - 3.14159);
        float len = 54.0 + 78.0 * hash12(vec2(fi, 2.0));
        float w = 1.0 + 1.6 * (1.0 - clamp(cr / len, 0.0, 1.0));
        float needle = hairline(da * cr, w) * step(cr, len) * (1.0 - smoothstep(len * 0.75, len, cr));
        float barb = 0.0;
        if (cr < len * 0.85) {
            float phase = cr / 14.0 + hash12(vec2(fi, 4.0)) * 6.0;
            float side = abs(fract(phase) - 0.5);
            float branch = hairline(da * cr - side * 8.0, 1.0) * step(0.0, da * cr - side * 8.0) * 0.40;
            barb = branch * smoothstep(len * 0.85, 18.0, cr);
        }
        needles = max(needles, max(needle, barb));
    }
    // fine hexagonal crystal lattice in the corners
    vec2 hexUV = c * 0.045;
    vec2 hq = vec2(hexUV.x, hexUV.y * 1.1547);
    vec2 hr = fract(hq) - 0.5;
    float hexLine = hairline(max(abs(hr.x), abs(hr.y + hr.x * 0.5)), 0.030);
    float lattice = hexLine * smoothstep(110.0, 14.0, cr) * 0.40;
    float frost = clamp(max(needles * 0.50, lattice), 0.0, 0.62) * fernMask;
    col = mix(col, SOBERANO_HIGHLIGHT, frost * 0.32);
    col += SOBERANO_ACCENT * frost * 0.045;

    // Slim ice crystal rim
    col = mix(col, SOBERANO_HIGHLIGHT, hairline(edge - 5.0, 2.2) * 0.30);
    col = mix(col, SOBERANO_ACCENT, hairline(edge - 10.0, 1.0) * 0.18);
    col = mix(col, ICE_BLUE, hairline(edge - 15.0, 0.8) * 0.10);

    // Gentle cold lens vignette
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    float vig = smoothstep(0.22, 0.94, length(cen));
    col *= 1.0 - vig * 0.09;
    col = mix(col, FROST_DEEP, vig * 0.05);

    // Drifting snow motes (sparse)
    float mote = step(0.9978, hash12(floor(px * 0.5)));
    col += SOBERANO_HIGHLIGHT * mote * 0.16;

    fragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}
