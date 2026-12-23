#version 300 es
// Blueprint Drafting Sheet — a technical drawing sheet: prussian-toned blueprint,
// 64/256px drafting grid, double sheet frame with zone ticks and centring marks,
// registration crosses, paper tooth and triangle marks.
// Static (no time uniform), so Hyprland only redraws on damage.
precision highp float;

in vec2 v_texcoord;
uniform sampler2D tex;
layout(location = 0) out vec4 fragColor;

const vec3  INK          = vec3(0.86, 0.93, 1.00);
const float INK_ALPHA    = 0.42;
const float OUTER_INSET  = 7.0;    // px from the screen edge
const float INNER_INSET  = 15.0;
const float MARK_DEPTH   = 9.0;    // centring triangles, inward from the inner frame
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

    // Soft prussian blueprint toning + gentle sheet vignette
    col = clamp(((col - 0.5) * 1.03) + 0.5, 0.0, 1.0);
    col = mix(col, col * vec3(0.92, 0.975, 1.05) + vec3(0.004, 0.012, 0.030), 0.24);
    vec2 cen = (uv - 0.5) * vec2(1.0, 1.2);
    col *= 1.0 - smoothstep(0.30, 0.96, length(cen)) * 0.10;

    // Drafting grid: minor every 64px, major every 256px (whisper subtle)
    float gxMinor = hairline(mod(px.x + 32.0, 64.0) - 32.0, 1.2);
    float gyMinor = hairline(mod(px.y + 32.0, 64.0) - 32.0, 1.2);
    float gxMajor = hairline(mod(px.x + 128.0, 256.0) - 128.0, 1.8);
    float gyMajor = hairline(mod(px.y + 128.0, 256.0) - 128.0, 1.8);
    float grid = max(max(gxMinor, gyMinor) * 0.050, max(gxMajor, gyMajor) * 0.095);
    col = mix(col, BLUEPRINT_LINE, grid);

    float dl = px.x, dr = res.x - px.x, db = px.y, dt = res.y - px.y;
    float edge = min(min(dl, dr), min(db, dt));

    float ink = 0.0;

    // sheet frame: thin outer trim line + heavier inner border line
    ink = max(ink, hairline(edge - OUTER_INSET, 1.2) * 0.80);
    ink = max(ink, hairline(edge - INNER_INSET, 1.8));

    // zone ticks between the two frame lines
    bool inBand = edge > OUTER_INSET && edge < INNER_INSET;
    if (inBand) {
        float horiz = (min(db, dt) < min(dl, dr)) ? 1.0 : 0.0;
        float cell  = horiz > 0.5 ? res.x / ZONES_X : res.y / ZONES_Y;
        float along = horiz > 0.5 ? px.x : px.y;
        float dTick = abs(along - floor(along / cell + 0.5) * cell);
        ink = max(ink, hairline(dTick, 1.0));
    }

    // centring marks: small triangles pointing inward at the middle of each edge
    vec2 mid = res * 0.5;
    float tri = 0.0;
    float hw = MARK_DEPTH * 0.62;
    float dyIn = min(db, dt) - INNER_INSET;
    if (dyIn >= 0.0 && dyIn <= MARK_DEPTH) {
        float hlf = hw * (1.0 - dyIn / MARK_DEPTH);
        tri = max(tri, 1.0 - smoothstep(hlf - 0.5, hlf + 0.5, abs(px.x - mid.x)));
    }
    float dxIn = min(dl, dr) - INNER_INSET;
    if (dxIn >= 0.0 && dxIn <= MARK_DEPTH) {
        float hlf = hw * (1.0 - dxIn / MARK_DEPTH);
        tri = max(tri, 1.0 - smoothstep(hlf - 0.5, hlf + 0.5, abs(px.y - mid.y)));
    }
    ink = max(ink, tri);

    // corner registration crosses just inside the inner frame
    vec2 cornerD = vec2(min(dl, dr), min(db, dt)) - vec2(INNER_INSET + 7.0);
    if (max(abs(cornerD.x), abs(cornerD.y)) < 4.5) {
        float regCross = max(hairline(cornerD.x, 1.2), hairline(cornerD.y, 1.2));
        ink = max(ink, regCross * 0.85);
    }

    // paper tooth (static grain) and prussian toning of deep shadows
    float g = hash(floor(px)) - 0.5;
    col += g * 0.015;
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    float shadow = pow(clamp(1.0 - luma, 0.0, 1.0), 4.0);
    col += shadow * vec3(0.000, 0.009, 0.026);

    col = mix(col, INK, clamp(ink, 0.0, 1.0) * INK_ALPHA);
    fragColor = vec4(col, src.a);
}
