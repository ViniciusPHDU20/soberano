#version 300 es
// Blueprint Drafting Sheet — turns the output into a technical drawing sheet:
// prussian-toned blueprint, full 64/256px drafting grid, double sheet frame with
// zone ticks and centring marks, registration crosses, paper tooth and triangle marks.
// Static (no time uniform), so Hyprland only redraws on damage.
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3  INK          = vec3(0.86, 0.93, 1.00);
const float INK_ALPHA    = 0.66;
const float OUTER_INSET  = 8.0;    // px from the screen edge
const float INNER_INSET  = 18.0;
const float MARK_DEPTH   = 11.0;   // centring triangles, inward from the inner frame
const float ZONES_X      = 8.0;
const float ZONES_Y      = 6.0;
const vec3  BLUEPRINT_LINE = vec3(0.55, 0.80, 1.00);

float hash(vec2 p) {
    p = fract(p * vec2(443.897, 441.423));
    p += dot(p, p.yx + 19.19);
    return fract((p.x + p.y) * p.x);
}

// 1 on a 1px line centred at distance 0, anti-aliased
float hairline(float d, float width) {
    return 1.0 - smoothstep(width * 0.5 - 0.5, width * 0.5 + 0.5, abs(d));
}

void main() {
    vec4 src = texture(tex, v_texcoord);
    vec3 col = src.rgb;
    vec2 uv = v_texcoord;
    vec2 res = vec2(textureSize(tex, 0));
    vec2 px = uv * res;

    // Prussian blueprint toning + deep sheet vignette
    col = clamp(((col - 0.5) * 1.05) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(0.80, 0.94, 1.12) + vec3(0.010, 0.030, 0.062), 0.36);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    col *= 1.0 - smoothstep(0.30, 0.96, length(cen)) * 0.18;

    // Drafting grid: minor every 64px, major every 256px
    float gxMinor = hairline(mod(px.x + 32.0, 64.0) - 32.0, 1.4);
    float gyMinor = hairline(mod(px.y + 32.0, 64.0) - 32.0, 1.4);
    float gxMajor = hairline(mod(px.x + 128.0, 256.0) - 128.0, 2.0);
    float gyMajor = hairline(mod(px.y + 128.0, 256.0) - 128.0, 2.0);
    float grid = max(max(gxMinor, gyMinor) * 0.10, max(gxMajor, gyMajor) * 0.18);
    col = mix(col, BLUEPRINT_LINE, grid);

    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));

    float ink = 0.0;

    // sheet frame: thin outer trim line + heavier inner border line
    ink = max(ink, hairline(edge - OUTER_INSET, 1.4) * 0.78);
    ink = max(ink, hairline(edge - INNER_INSET, 2.2));

    // zone ticks between the two frame lines
    bool inBand = edge > OUTER_INSET && edge < INNER_INSET;
    if (inBand) {
        float horiz = (min(db, dt) < min(dl, dr)) ? 1.0 : 0.0;
        float cell  = horiz > 0.5 ? res.x / ZONES_X : res.y / ZONES_Y;
        float along = horiz > 0.5 ? px.x : px.y;
        float dTick = abs(along - floor(along / cell + 0.5) * cell);
        ink = max(ink, hairline(dTick, 1.2));
    }

    // centring marks: small triangles pointing inward at the middle of each edge
    vec2 mid = res * 0.5;
    float tri = 0.0;
    float hw = MARK_DEPTH * 0.62;
    float dyIn = min(db, dt) - INNER_INSET;
    if (dyIn >= 0.0 && dyIn <= MARK_DEPTH) {
        float hlf = hw * (1.0 - dyIn / MARK_DEPTH);
        tri = max(tri, 1.0 - smoothstep(hlf - 0.6, hlf + 0.6, abs(px.x - mid.x)));
    }
    float dxIn = min(dl, dr) - INNER_INSET;
    if (dxIn >= 0.0 && dxIn <= MARK_DEPTH) {
        float hlf = hw * (1.0 - dxIn / MARK_DEPTH);
        tri = max(tri, 1.0 - smoothstep(hlf - 0.6, hlf + 0.6, abs(px.y - mid.y)));
    }
    ink = max(ink, tri);

    // corner registration crosses just inside the inner frame
    vec2 cornerD = vec2(min(dl, dr), min(db, dt)) - vec2(INNER_INSET + 8.0);
    if (max(abs(cornerD.x), abs(cornerD.y)) < 6.0) {
        float regCross = max(hairline(cornerD.x, 1.6), hairline(cornerD.y, 1.6));
        ink = max(ink, regCross * 0.88);
    }

    // paper tooth (static grain) and prussian toning of deep shadows
    float g = hash(floor(px)) - 0.5;
    col += g * 0.030;
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    float shadow = pow(clamp(1.0 - luma, 0.0, 1.0), 4.0);
    col += shadow * vec3(0.000, 0.016, 0.044);

    col = mix(col, INK, clamp(ink, 0.0, 1.0) * INK_ALPHA);
    fragColor = vec4(col, src.a);
}
