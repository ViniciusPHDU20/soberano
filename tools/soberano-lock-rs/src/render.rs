//! wgpu renderer: wallpaper/background shader, rounded-rectangle SDF shader
//! and glyphon text. One device/queue is shared across every locked output.

use crate::presets;
use crate::theme::{Color, ResolvedTheme};
use glyphon::cosmic_text::Align;
use glyphon::{
    Attrs, Buffer, Cache, Family, FontSystem, Metrics, Resolution, Shaping, SwashCache, TextArea,
    TextAtlas, TextBounds, TextRenderer, Viewport, Weight, Wrap,
};
use raw_window_handle::{
    DisplayHandle, HasDisplayHandle, RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle,
    WaylandWindowHandle,
};
use std::ffi::c_void;
use std::ptr::NonNull;
use wayland_client::protocol::wl_surface;
use wayland_client::Proxy;
use wgpu::{
    BindGroup, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry,
    BindingResource, BindingType, BlendState, BufferBindingType, BufferDescriptor, BufferUsages,
    ColorTargetState, ColorWrites, CommandEncoderDescriptor, CompositeAlphaMode,
    CurrentSurfaceTexture, DeviceDescriptor, Extent3d, FilterMode, FragmentState,
    InstanceDescriptor, LoadOp, MultisampleState, Operations, Origin3d, PipelineCompilationOptions,
    PipelineLayoutDescriptor, PresentMode, PrimitiveState, RenderPassColorAttachment,
    RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor, RequestAdapterOptions,
    SamplerBindingType, SamplerDescriptor, ShaderModuleDescriptor, ShaderSource, ShaderStages,
    StoreOp, Surface, SurfaceColorSpace, SurfaceConfiguration, SurfaceTargetUnsafe,
    TextureAspect, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType,
    TextureUsages, TextureViewDimension, TexelCopyBufferLayout, TexelCopyTextureInfo,
    VertexAttribute, VertexBufferLayout, VertexState, VertexStepMode,
};

const MAX_RECTS: usize = 128;
const RECT_STRIDE: usize = 64; // 16 floats

const KIND_RECT: f32 = 0.0;
const KIND_CHAMFER: f32 = 1.0;
const KIND_GLASS: f32 = 2.0;
const KIND_STRIPE: f32 = 3.0;
const KIND_ENGRAVED: f32 = 4.0;
const KIND_TECH: f32 = 5.0;
const KIND_RING: f32 = 6.0;
const KIND_UNDERLINE: f32 = 7.0;
const KIND_GLOW: f32 = 8.0;
const KIND_RADAR_SWEEP: f32 = 9.0;
const KIND_ECLIPSE_ARC: f32 = 10.0;

pub enum UiTone {
    Accent,
    Error,
    Warning,
}

/// Visual login mode / session pill rendered inside Greeter across all 23 layouts.
#[derive(Clone, Debug)]
pub struct ProfilePill {
    pub label: String,
    pub active: bool,
    pub hovered: bool,
}

/// Logical-pixel bounding box of one rendered profile pill (shared 1:1 between
/// `render_output` and `wl_pointer` click/hover hit-testing).
#[derive(Clone, Copy, Debug)]
pub struct ProfileHitRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub index: usize,
}

/// Per-frame UI text snapshot shared by every output.
pub struct UiModel {
    pub clock: String,
    pub date: String,
    pub user: String,
    /// Already-masked bullets, or the placeholder when empty.
    pub input: String,
    pub input_placeholder: bool,
    pub status: Option<(String, UiTone)>,
    pub caps: bool,
    pub hint: Option<String>,
    /// Optional login profile/session selector pills (non-empty in Greeter mode).
    pub profile_pills: Vec<ProfilePill>,
    /// Horizontal shake offset in reference px (1080p logical space).
    pub shake_ref_px: f32,
    /// Elapsed wall-clock seconds since lock started (wrapped for float precision).
    pub time_sec: f32,
    /// Smooth cubic ease-out entrance progress (`0.0..=1.0`).
    pub entrance: f32,
    /// Brief tactile pulse (`0.0..=1.0`) triggered on keystroke.
    pub key_pulse: f32,
    /// Decaying kinetic energy (`0.0..=1.0`) accumulated while actively typing.
    pub typing_energy: f32,
    /// Crimson shockwave flash (`0.0..=1.0`) on denied password.
    pub error_flash: f32,
    /// True while PAM authentication worker is running.
    pub checking: bool,
    /// Current password character count (drives bottom charge bar, never reveals content).
    pub pw_len: u32,
    /// Smoothly damped normalized pointer coordinates (`0.0..=1.0`).
    pub mouse_uv: [f32; 2],
}

#[derive(Debug)]
struct WaylandDisplay(NonNull<c_void>);
// The raw wl_display pointer is owned by the Wayland connection which outlives
// the wgpu instance in LockApp.
unsafe impl Send for WaylandDisplay {}
unsafe impl Sync for WaylandDisplay {}

impl HasDisplayHandle for WaylandDisplay {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, raw_window_handle::HandleError> {
        let raw = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(self.0));
        // SAFETY: self.0 is the live wl_display pointer for the connection.
        Ok(unsafe { DisplayHandle::borrow_raw(raw) })
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BgUniform {
    cover: [f32; 4],
    params: [f32; 4],
    overlay: [f32; 4],
    canvas: [f32; 4],
    viewport: [f32; 4],
    accent: [f32; 4],
    secondary: [f32; 4],
    fx: [f32; 4],
    anim: [f32; 4],
    interact: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct RectInstance {
    rect: [f32; 4],
    params: [f32; 4],
    fill: [f32; 4],
    border: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct RectUniform {
    viewport: [f32; 4],
    interact: [f32; 4],
}

const BG_WGSL: &str = r#"
struct BgU {
    cover: vec4<f32>,
    params: vec4<f32>,
    overlay: vec4<f32>,
    canvas: vec4<f32>,
    viewport: vec4<f32>,
    accent: vec4<f32>,
    secondary: vec4<f32>,
    fx: vec4<f32>,
    anim: vec4<f32>,
    interact: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: BgU;
@group(0) @binding(1) var bg_tex: texture_2d<f32>;
@group(0) @binding(2) var bg_samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> VOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let v = pts[vi];
    var out: VOut;
    out.pos = vec4<f32>(v, 0.0, 1.0);
    out.uv = vec2<f32>(v.x * 0.5 + 0.5, 0.5 - v.y * 0.5);
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let d = dot(q, q + vec2<f32>(45.32, 45.32));
    return fract((q.x + d) * (q.y + d));
}

fn sample_bg(uv: vec2<f32>) -> vec3<f32> {
    let ease = clamp(u.anim.y, 0.0, 1.0);
    let par = (u.interact.xy - vec2<f32>(0.5, 0.5)) * 0.022;
    let zoom = 1.0 / (1.036 + (1.0 - ease) * 0.045);
    let centered = (uv - vec2<f32>(0.5, 0.5)) * zoom + par;
    let tuv = vec2<f32>(0.5, 0.5) + centered * u.cover.xy;
    let clamped = clamp(tuv, vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));
    return textureSampleLevel(bg_tex, bg_samp, clamped, 0.0).rgb;
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    var rgb: vec3<f32>;
    if (u.cover.z > 0.5) {
        let r = u.params.x;
        if (r > 0.5) {
            // 32-tap Vogel spiral disk Gaussian blur: circular bokeh with zero 5x5 grid stippling
            var acc = sample_bg(in.uv) * 1.15;
            var wsum = 1.15;
            let golden = 2.39996323;
            for (var i = 0; i < 32; i = i + 1) {
                let fi = f32(i) + 0.5;
                let rn = sqrt(fi / 32.0);
                let ang = fi * golden;
                let dir = vec2<f32>(cos(ang), sin(ang));
                let off = dir * (rn * r);
                let w = exp(-rn * rn * 2.2);
                acc = acc + sample_bg(in.uv + off * u.viewport.zw) * w;
                wsum = wsum + w;
            }
            rgb = acc / wsum;
        } else {
            rgb = sample_bg(in.uv);
        }
    } else {
        rgb = u.canvas.rgb;
    }
    let lum = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    rgb = mix(rgb, vec3<f32>(lum, lum, lum), clamp(u.params.y, 0.0, 1.0));
    rgb = mix(rgb, u.overlay.rgb, clamp(u.params.z, 0.0, 1.0));
    rgb = mix(rgb, u.overlay.rgb, clamp(u.params.w, 0.0, 1.0));

    // Edge vignette
    let dist_center = length((in.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.15, 1.0));
    let vig = smoothstep(0.32, 1.02, dist_center) * clamp(u.fx.z, 0.0, 1.0);
    rgb = mix(rgb, u.overlay.rgb * 0.18, vig * 0.78);

    // Procedural Matugen-tinted surface material overlays
    let mat = u.fx.x;
    let mstr = clamp(u.fx.y, 0.0, 1.0);
    let px = in.uv * u.viewport.xy;
    if (mstr > 0.01) {
        if (mat > 0.5 && mat < 1.5) {
            // 1: frost — subtle diagonal glass specular wash
            let diag = 1.0 - abs((in.uv.x * 0.65 + in.uv.y * 0.75) - 0.55);
            let sheen = pow(clamp(diag, 0.0, 1.0), 4.0) * 0.10 * mstr;
            rgb = rgb + mix(vec3<f32>(1.0, 1.0, 1.0), u.accent.rgb, 0.35) * sheen;
        } else if (mat >= 1.5 && mat < 2.5) {
            // 2: scanlines — crisp CRT horizontal raster lines
            let line = step(0.55, fract(px.y * 0.25));
            rgb = rgb * (1.0 - line * 0.14 * mstr);
            rgb = rgb + u.accent.rgb * (1.0 - line) * 0.018 * mstr;
        } else if (mat >= 2.5 && mat < 3.5) {
            // 3: grid — Blueprint / Sonar technical micro-grid + major grid
            let gx = step(0.965, fract(px.x / 32.0));
            let gy = step(0.965, fract(px.y / 32.0));
            let minor = max(gx, gy);
            let mx = step(0.990, fract(px.x / 128.0));
            let my = step(0.990, fract(px.y / 128.0));
            let major = max(mx, my);
            rgb = mix(rgb, u.accent.rgb, (minor * 0.065 + major * 0.11) * mstr);
        } else if (mat >= 3.5 && mat < 4.5) {
            // 4: hatch — 45-degree tactical diagonal hatching
            let h = step(0.935, fract((px.x + px.y) / 18.0));
            rgb = mix(rgb, u.accent.rgb, h * 0.045 * mstr);
        } else if (mat >= 4.5 && mat < 5.5) {
            // 5: washi — subtle vertical architectural paper grain
            let stripe = step(0.955, fract(px.x / 22.0));
            rgb = mix(rgb, u.accent.rgb, stripe * 0.045 * mstr);
        } else if (mat >= 5.5 && mat < 6.5) {
            // 6: aurora — dual radial atmospheric glow drifting gently on Lissajous curves
            let t = u.anim.x;
            let drift1 = vec2<f32>(sin(t * 0.22) * 0.08, cos(t * 0.17) * 0.06);
            let drift2 = vec2<f32>(cos(t * 0.19) * 0.08, sin(t * 0.23) * 0.06);
            let p1 = in.uv - (vec2<f32>(0.20, 0.18) + drift1);
            let p2 = in.uv - (vec2<f32>(0.82, 0.80) + drift2);
            let breath = 0.88 + 0.12 * sin(t * 0.85);
            let g1 = exp(-dot(p1, p1) * 4.6);
            let g2 = exp(-dot(p2, p2) * 4.4);
            rgb = rgb + (u.accent.rgb * g1 * 0.17 + u.secondary.rgb * g2 * 0.14) * mstr * breath;
        } else if (mat >= 6.5) {
            // 7: vignette — dramatic ceremonial focal aura + deep perimeter
            let pc = in.uv - vec2<f32>(0.50, 0.34);
            let breath = 0.84 + 0.16 * sin(u.anim.x * 1.15);
            let aura = exp(-dot(pc, pc) * 6.2) * 0.15 * mstr * max(u.fx.w, 0.25) * breath;
            rgb = rgb + u.accent.rgb * aura;
        }
    }

    // Per-theme living ambient GPU shader layer (u.anim.z = ambient_fx_id 1..=12)
    let afx = u.anim.z;
    let t = u.anim.x;
    let energy = clamp(u.anim.w, 0.0, 1.0);
    let aspect = u.viewport.x / max(u.viewport.y, 1.0);
    let mouse_d = length((in.uv - u.interact.xy) * vec2<f32>(aspect, 1.0));
    if (afx > 0.5) {
        let boost = 1.0 + energy * 0.45;
        if (afx < 1.5) {
            // 1: biolum-dome — underwater flowing light caustics + rising deep-sea bioluminescent spores
            let c1 = sin(in.uv.x * 9.0 + t * 0.8 + sin(in.uv.y * 5.0 - t * 0.5));
            let c2 = cos(in.uv.y * 8.0 - t * 0.65 + cos(in.uv.x * 6.0 + t * 0.4));
            let caustic = pow(max(0.0, c1 * c2), 3.0) * 0.09 * boost;
            rgb = rgb + mix(u.accent.rgb, u.secondary.rgb, in.uv.y) * caustic;
            for (var layer = 0; layer < 2; layer = layer + 1) {
                let fl = f32(layer);
                let cols = 7.0 + fl * 5.0;
                let speed = 0.045 + fl * 0.032;
                let p = vec2<f32>(in.uv.x * aspect, in.uv.y + t * speed) * cols;
                let cell = floor(p);
                let f = fract(p) - vec2<f32>(0.5, 0.5);
                let rnd = hash21(cell + vec2<f32>(fl * 17.3, fl * 9.1));
                if (rnd > 0.64) {
                    let phase = rnd * 6.2831853;
                    let sway = vec2<f32>(sin(t * (0.75 + rnd * 0.5) + phase) * 0.26, (rnd - 0.5) * 0.3);
                    let d = length(f - sway);
                    let rad = 0.052 + fract(rnd * 13.7) * 0.052;
                    let pulse = 0.55 + 0.45 * sin(t * (1.4 + rnd) + phase);
                    let halo = smoothstep(rad * 2.5, 0.0, d) * 0.16 * pulse * boost;
                    let core = smoothstep(rad * 0.65, 0.0, d) * 0.24 * pulse * boost;
                    let tint_c = mix(u.accent.rgb, u.secondary.rgb, fract(rnd * 7.3));
                    rgb = rgb + tint_c * (halo + core);
                }
            }
        } else if (afx < 2.5) {
            // 2: sakura-corner — 3-layer tumbling cherry-blossom petals with wind gusts
            let gust = sin(t * 0.45) * 0.03;
            for (var layer = 0; layer < 3; layer = layer + 1) {
                let fl = f32(layer);
                let cols = 5.0 + fl * 3.5;
                let p = vec2<f32>(
                    in.uv.x * aspect + t * (0.065 + fl * 0.022) + gust,
                    in.uv.y - t * (0.075 + fl * 0.026),
                ) * cols;
                let cell = floor(p);
                let f = fract(p) - vec2<f32>(0.5, 0.5);
                let rnd = hash21(cell + vec2<f32>(fl * 31.7, fl * 11.4));
                if (rnd > 0.56) {
                    let ang = t * (1.1 + rnd * 1.1) + rnd * 6.2831853;
                    let ca = cos(ang);
                    let sa = sin(ang);
                    let off = f - vec2<f32>(sin(t * 1.1 + rnd * 6.28) * 0.22, (fract(rnd * 9.3) - 0.5) * 0.28);
                    let rot = vec2<f32>(off.x * ca - off.y * sa, off.x * sa + off.y * ca);
                    let petal_d = length(rot * vec2<f32>(1.0, 2.25));
                    let soft = smoothstep(0.12, 0.015, petal_d) * (0.28 - fl * 0.055) * boost;
                    let col = mix(u.accent.rgb, u.secondary.rgb, fract(rnd * 5.1));
                    rgb = rgb + col * soft;
                }
            }
        } else if (afx < 3.5) {
            // 3: aurora-dual — flowing multi-curtain vertical Aurora Borealis waves
            let x = in.uv.x * 4.5;
            let wave1 = sin(x + t * 0.55 + sin(x * 1.7 - t * 0.35));
            let wave2 = cos(x * 1.35 - t * 0.42 + sin(x * 0.9 + t * 0.28));
            let band1 = exp(-abs(in.uv.y - (0.30 + wave1 * 0.14)) * 7.5);
            let band2 = exp(-abs(in.uv.y - (0.52 + wave2 * 0.16)) * 6.5);
            let rays = 0.65 + 0.35 * sin(in.uv.x * 48.0 + t * 1.6 + wave1 * 3.0);
            rgb = rgb + (u.accent.rgb * band1 * 0.26 + u.secondary.rgb * band2 * 0.22) * rays * boost;
        } else if (afx < 4.5) {
            // 4: cyber-hud / rog-deck — falling neon data streaks + tactical scanner sweep
            let cols = 38.0;
            let gx = floor(in.uv.x * cols);
            let fx_c = fract(in.uv.x * cols) - 0.5;
            let rnd = hash21(vec2<f32>(gx, 13.7));
            if (rnd > 0.38) {
                let sp = 0.22 + rnd * 0.38;
                let y_head = fract(in.uv.y - t * sp + rnd * 7.1);
                let tail = smoothstep(0.76, 1.0, y_head) * smoothstep(0.24, 0.0, abs(fx_c));
                let col = mix(u.accent.rgb, u.secondary.rgb, step(0.75, rnd));
                rgb = rgb + col * tail * 0.16 * boost;
            }
            let sweep = fract(t * 0.22);
            let beam = exp(-abs(in.uv.y - sweep) * 44.0) * 0.14 * boost;
            rgb = rgb + u.accent.rgb * beam;
        } else if (afx < 5.5) {
            // 5: retro-tty / tape-cassette — rolling CRT phosphor refresh wave + subtle analog horizon glow
            let sweep = fract(t * 0.26);
            let beam = exp(-abs(in.uv.y - sweep) * 32.0) * 0.14 * boost;
            let sub_beam = exp(-abs(in.uv.y - fract(sweep + 0.5)) * 75.0) * 0.06;
            let horiz = exp(-abs(in.uv.y - 0.52) * 9.0) * (0.05 + 0.04 * sin(t * 1.3));
            rgb = rgb + u.accent.rgb * (beam + sub_beam) + u.secondary.rgb * horiz * boost;
        } else if (afx < 6.5) {
            // 6: portal-ring — swirling dimensional spiral vortex centered at (0.5, 0.32)
            let dp = (in.uv - vec2<f32>(0.50, 0.32)) * vec2<f32>(aspect, 1.0);
            let r = length(dp);
            let ang = atan2(dp.y, dp.x);
            let swirl = sin(ang * 5.0 - r * 26.0 + t * 2.8) * 0.5 + 0.5;
            let swirl2 = cos(ang * 3.0 + r * 18.0 - t * 1.9) * 0.5 + 0.5;
            let ring_mask = exp(-r * r * 14.0) * smoothstep(0.02, 0.10, r);
            let v_col = mix(u.accent.rgb, u.secondary.rgb, swirl2);
            rgb = rgb + v_col * (swirl * 0.28 + swirl2 * 0.16) * ring_mask * boost;
        } else if (afx < 7.5) {
            // 7: baphomet-altar — rising glowing ember sparks + ceremonial heat shimmer
            for (var layer = 0; layer < 2; layer = layer + 1) {
                let fl = f32(layer);
                let cols = 10.0 + fl * 8.0;
                let p = vec2<f32>(in.uv.x * aspect, in.uv.y + t * (0.09 + fl * 0.05)) * cols;
                let cell = floor(p);
                let f = fract(p) - vec2<f32>(0.5, 0.5);
                let rnd = hash21(cell + vec2<f32>(fl * 23.1, 4.7));
                if (rnd > 0.62) {
                    let drift = vec2<f32>(sin(t * (2.2 + rnd) + rnd * 9.0) * 0.28, (fract(rnd * 5.7) - 0.5) * 0.32);
                    let d = length(f - drift);
                    let spark = smoothstep(0.07, 0.0, d) * (0.55 + 0.45 * sin(t * 4.0 + rnd * 12.0));
                    let col = mix(u.accent.rgb, u.secondary.rgb, fract(rnd * 3.9));
                    rgb = rgb + col * spark * 0.42 * boost;
                }
            }
        } else if (afx < 8.5) {
            // 8: crimson-eclipse — pulsing solar eclipse corona tendrils
            let dp = (in.uv - vec2<f32>(0.50, 0.30)) * vec2<f32>(aspect, 1.0);
            let r = length(dp);
            let ang = atan2(dp.y, dp.x);
            let rays = 0.5 + 0.5 * sin(ang * 7.0 + t * 0.9) * cos(ang * 4.0 - t * 0.65);
            let corona = exp(-abs(r - 0.165) * 22.0) * (0.20 + 0.16 * rays) * boost;
            rgb = rgb + mix(u.accent.rgb, u.secondary.rgb, rays) * corona;
        } else if (afx < 9.5) {
            // 9: frost-glass / macos-dock — liquid-glass light caustics + crystalline frost motes
            let w1 = sin(in.uv.x * 5.0 + t * 0.55 + u.interact.x * 2.0);
            let w2 = cos(in.uv.y * 4.5 - t * 0.48 + u.interact.y * 2.0);
            let sheen = pow(max(0.0, w1 * w2), 2.0) * 0.10 * boost;
            rgb = rgb + mix(vec3<f32>(1.0, 1.0, 1.0), u.accent.rgb, 0.55) * sheen;
            let p = vec2<f32>(in.uv.x * aspect + t * 0.02, in.uv.y - t * 0.03) * 11.0;
            let rnd = hash21(floor(p));
            if (rnd > 0.72) {
                let d = length(fract(p) - vec2<f32>(0.5, 0.5));
                let tw = 0.5 + 0.5 * sin(t * 2.6 + rnd * 15.0);
                rgb = rgb + mix(vec3<f32>(1.0, 1.0, 1.0), u.accent.rgb, 0.4) * smoothstep(0.055, 0.0, d) * 0.26 * tw;
            }
        } else if (afx < 10.5) {
            // 10: everforest / velvet / archipelago — warm floating fireflies & luminous bokeh orbs
            for (var layer = 0; layer < 2; layer = layer + 1) {
                let fl = f32(layer);
                let cols = 6.0 + fl * 4.0;
                let p = vec2<f32>(in.uv.x * aspect + sin(t * 0.08 + fl) * 0.4, in.uv.y + t * (0.022 + fl * 0.015)) * cols;
                let cell = floor(p);
                let f = fract(p) - vec2<f32>(0.5, 0.5);
                let rnd = hash21(cell + vec2<f32>(fl * 19.7, 7.3));
                if (rnd > 0.62) {
                    let pos_f = vec2<f32>(sin(t * 0.9 + rnd * 9.0) * 0.28, cos(t * 0.7 + rnd * 11.0) * 0.26);
                    let d = length(f - pos_f);
                    let tw = 0.55 + 0.45 * sin(t * (1.8 + rnd) + rnd * 10.0);
                    let glow_orb = smoothstep(0.16, 0.0, d) * 0.14 + smoothstep(0.045, 0.0, d) * 0.24;
                    let col = mix(u.accent.rgb, u.secondary.rgb, fract(rnd * 6.3));
                    rgb = rgb + col * glow_orb * tw * boost;
                }
            }
        } else if (afx < 11.5) {
            // 11: zen / nordic / origami — serene flowing twilight silk mist ribbons
            let ribbon1 = sin(in.uv.x * 3.4 - t * 0.42 + sin(in.uv.y * 2.5 + t * 0.25));
            let ribbon2 = cos(in.uv.x * 2.2 + t * 0.30 - in.uv.y * 3.0);
            let mist = exp(-abs(in.uv.y - (0.50 + ribbon1 * 0.16)) * 5.5) * 0.11
                     + exp(-abs(in.uv.y - (0.32 + ribbon2 * 0.12)) * 6.5) * 0.08;
            rgb = rgb + mix(u.accent.rgb, u.secondary.rgb, in.uv.x) * mist * boost;
        } else {
            // 12: stealth / swiss / blueprint / chronos / sonar — sweeping architectural horizon glint
            let sweep_x = fract(t * 0.16);
            let glint = exp(-abs(in.uv.x - sweep_x) * 24.0) * 0.075 * boost;
            let pulse = (0.5 + 0.5 * sin(t * 1.2)) * 0.04;
            rgb = rgb + u.accent.rgb * (glint + pulse * (1.0 - dist_center));
        }

        // Interactive cursor spotlight across all living themes (tracks real wl_pointer!)
        let cursor_glow = exp(-mouse_d * mouse_d * 10.5) * (0.095 + energy * 0.06);
        rgb = rgb + mix(u.accent.rgb, u.secondary.rgb, 0.25) * cursor_glow;
    }

    // Crimson perimeter shockwave on wrong password (u.interact.w = error_flash)
    let err = clamp(u.interact.w, 0.0, 1.0);
    if (err > 0.005) {
        let rim = smoothstep(0.28, 0.96, dist_center);
        rgb = mix(rgb, vec3<f32>(0.85, 0.08, 0.12), rim * err * 0.52);
    }

    // Smooth windup entrance fade from dark canvas
    let ease = clamp(u.anim.y, 0.0, 1.0);
    rgb = mix(u.canvas.rgb * 0.15, rgb, smoothstep(0.0, 1.0, ease));

    return vec4<f32>(rgb, 1.0);
}
"#;

const RECT_WGSL: &str = r#"
struct RectU {
    viewport: vec4<f32>,
    interact: vec4<f32>,
};
@group(0) @binding(0) var<uniform> ru: RectU;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) params: vec4<f32>,
    @location(3) fill: vec4<f32>,
    @location(4) border: vec4<f32>,
};

@vertex
fn vs_rect(
    @builtin(vertex_index) vi: u32,
    @location(0) rect: vec4<f32>,
    @location(1) params: vec4<f32>,
    @location(2) fill: vec4<f32>,
    @location(3) border: vec4<f32>,
) -> VOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    );
    let c = corners[vi];
    let px = rect.xy + c * rect.zw;
    var out: VOut;
    out.pos = vec4<f32>(
        px.x / ru.viewport.x * 2.0 - 1.0,
        1.0 - px.y / ru.viewport.y * 2.0,
        0.0,
        1.0,
    );
    out.local = c * rect.zw;
    out.size = rect.zw;
    out.params = params;
    out.fill = fill;
    out.border = border;
    return out;
}

fn sdf_round_box(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - (half - vec2<f32>(r, r));
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_rect(in: VOut) -> @location(0) vec4<f32> {
    let size = in.size;
    let half = size * 0.5;
    let p = in.local - half;
    let r = min(in.params.x, min(size.x, size.y) * 0.5);
    let bw = in.params.y;
    let kind = in.params.z;
    let extra = in.params.w;
    let aa = 0.75;
    let t = ru.viewport.z;
    let ease = ru.viewport.w;
    let cursor_dist = length(in.pos.xy - ru.interact.xy);
    let cursor_glint = exp(-cursor_dist * cursor_dist / 42000.0) * 0.24;

    // 10: rotating eclipse solar highlight arc gliding around rim
    if (kind >= 9.5) {
        let rad = max(1.0, min(half.x, half.y) - bw * 0.5 - 1.0);
        let d = abs(length(p) - rad) - bw * 0.5;
        let cov = 1.0 - smoothstep(-aa, aa, d);
        let ang = atan2(p.y, p.x);
        let flare = pow(0.5 + 0.5 * cos(ang - t * 1.15), 6.0);
        return vec4<f32>(in.border.rgb, in.border.a * cov * flare * ease);
    }

    // 9: live rotating GPU radar sonar sweep cone + blinking radar blips hit by beam!
    if (kind >= 8.5) {
        let rad = max(1.0, min(half.x, half.y) - 1.0);
        let rdist = length(p);
        let inside = 1.0 - smoothstep(rad - aa, rad + aa, rdist);
        let sweep_ang = t * 1.15;
        let ang = atan2(p.y, p.x);
        let rel = fract((ang - sweep_ang) / 6.2831853);
        let trail = pow(rel, 4.6) * smoothstep(1.0, 0.96, rel);
        let needle = smoothstep(0.986, 0.998, rel) * 0.92;
        let radial_fade = 0.35 + 0.65 * clamp(rdist / rad, 0.0, 1.0);
        var intensity = (trail * 0.36 + needle * 0.62) * radial_fade;

        // 3 tactical blips inside the radar disc that flare brightly right after the sweep passes!
        var blips = array<vec2<f32>, 3>(
            vec2<f32>(0.42, -0.34),
            vec2<f32>(-0.52, 0.26),
            vec2<f32>(0.24, 0.58),
        );
        for (var bi = 0; bi < 3; bi = bi + 1) {
            let bp = blips[bi] * rad;
            let bd = length(p - bp);
            let bang = atan2(bp.y, bp.x);
            let age = fract((sweep_ang - bang) / 6.2831853);
            let fade = exp(-age * 4.2);
            let dot_g = smoothstep(10.5, 0.0, bd) * fade * 1.15;
            let ring_g = smoothstep(2.5, 0.0, abs(bd - (10.0 + age * 22.0))) * fade * 0.45;
            intensity = intensity + dot_g + ring_g;
        }

        let alpha = clamp(intensity, 0.0, 1.0) * inside * in.border.a * ease;
        return vec4<f32>(in.border.rgb, alpha);
    }

    // 8: soft radial ambient glow halo (extra > 0.5 enables gentle breathing + typing boost)
    if (kind >= 7.5) {
        let rnorm = length(p / max(half, vec2<f32>(1.0, 1.0)));
        let g = pow(clamp(1.0 - rnorm, 0.0, 1.0), 2.25);
        let breath = select(1.0, 0.80 + 0.20 * sin(t * 1.65) + ru.interact.w * 0.28, extra > 0.5);
        return vec4<f32>(in.fill.rgb, in.fill.a * g * breath * ease);
    }

    // 6: crisp circle / concentric orbital ring
    // extra > 0.5 => clockwise rotating dashed dial; extra < -0.5 => counter-clockwise dashed dial
    if (kind >= 5.5 && kind < 6.5) {
        let rad = max(1.0, min(half.x, half.y) - bw * 0.5 - 1.0);
        let d = abs(length(p) - rad) - bw * 0.5;
        var cov = 1.0 - smoothstep(-aa, aa, d);
        let ticks = abs(extra);
        if (ticks > 0.5) {
            let speed = select(-0.28, 0.42, extra > 0.0) * (1.0 + ru.interact.w * 0.85);
            let ang = atan2(p.y, p.x) + t * speed;
            let dash = smoothstep(-0.12, 0.12, sin(ang * ticks));
            cov = cov * (0.20 + 0.80 * dash);
        }
        return vec4<f32>(in.border.rgb, in.border.a * cov * ease);
    }

    // 7: minimalist bottom-underline field
    if (kind >= 6.5 && kind < 7.5) {
        let d = sdf_round_box(p, half, r);
        let cov = 1.0 - smoothstep(-aa, aa, d);
        let uv_y = clamp(in.local.y / max(size.y, 1.0), 0.0, 1.0);
        var col = vec4<f32>(in.fill.rgb, in.fill.a * (0.35 + 0.65 * uv_y));
        let line_mix = smoothstep(size.y - bw - 0.6, size.y - bw + 0.4, in.local.y);
        col = mix(col, in.border, line_mix);
        col = vec4<f32>(col.rgb + in.border.rgb * cursor_glint * 0.45, col.a);
        return vec4<f32>(col.rgb, col.a * cov * ease);
    }

    // 1: 45-degree chamfered cut-corner tactical panel
    var d: f32;
    if (kind >= 0.5 && kind < 1.5) {
        let cut = min(in.params.x, min(size.x, size.y) * 0.42);
        let q = abs(p) - half;
        let d_box = max(q.x, q.y);
        let d_cham = (abs(p.x) + abs(p.y) - (half.x + half.y - cut)) * 0.70710678;
        d = max(d_box, d_cham);
    } else {
        d = sdf_round_box(p, half, r);
    }

    let coverage = 1.0 - smoothstep(-aa, aa, d);
    var col = in.fill;

    // 2: frosted glass sheen + specular top rim + dynamic cursor highlight
    if (kind >= 1.5 && kind < 2.5) {
        let uv = in.local / max(size, vec2<f32>(1.0, 1.0));
        let sheen = clamp(1.0 - (uv.x * 0.42 + uv.y * 0.85), 0.0, 1.0) * 0.075;
        let top_rim = exp(-in.local.y * 0.42) * 0.14;
        col = vec4<f32>(col.rgb + vec3<f32>(sheen + top_rim) + in.border.rgb * cursor_glint * 0.35, col.a);
    }

    // 5: internal CRT scanlines (extra < 0.5) or CAD micro-grid (extra >= 0.5)
    if (kind >= 4.5 && kind < 5.5) {
        if (extra < 0.5) {
            let sl = step(0.68, fract(in.local.y * 0.25));
            col = vec4<f32>(mix(col.rgb, in.border.rgb, sl * 0.06), col.a);
        } else {
            let gx = step(0.955, fract(in.local.x / 24.0));
            let gy = step(0.955, fract(in.local.y / 24.0));
            col = vec4<f32>(mix(col.rgb, in.border.rgb, max(gx, gy) * 0.09), col.a);
        }
    }

    if (bw > 0.0) {
        let border_mix = smoothstep(-bw - 0.5, -bw + 0.5, d);
        let lit_border = vec4<f32>(in.border.rgb + in.border.rgb * cursor_glint * 0.65, in.border.a);
        col = mix(col, lit_border, border_mix);
    }

    // 3: structural bold accent stripe (extra > 0 => left stripe; extra < 0 => top stripe)
    if (kind >= 2.5 && kind < 3.5) {
        if (extra > 0.5) {
            let sm = 1.0 - smoothstep(extra - 0.5, extra + 0.5, in.local.x);
            col = mix(col, in.border, sm);
        } else if (extra < -0.5) {
            let sm = 1.0 - smoothstep(-extra - 0.5, -extra + 0.5, in.local.y);
            col = mix(col, in.border, sm);
        }
    }

    // 4: double engraved bezel (inner hairline filigree border inset by `extra` px)
    if (kind >= 3.5 && kind < 4.5) {
        let gap = max(5.5, extra);
        let inner_d = abs(d + bw + gap);
        let inner_mix = 1.0 - smoothstep(0.4, 1.35, inner_d);
        let inner_col = vec4<f32>(in.border.rgb, in.border.a * (0.55 + cursor_glint));
        col = mix(col, inner_col, inner_mix * 0.72);
    }

    return vec4<f32>(col.rgb, col.a * coverage * ease);
}
"#;

/// A wgpu surface wrapping one wl_surface (lock surface or debug window).
pub struct RenderTarget {
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    logical: (u32, u32),
    buffer_scale: u32,
    needs_configure: bool,
}

impl RenderTarget {
    pub fn logical_size(&self) -> (u32, u32) {
        self.logical
    }

    /// Configures the wgpu swapchain at `logical * buffer_scale`. The wl_surface
    /// must already advertise `wl_surface.set_buffer_scale(buffer_scale)`.
    pub fn configure(&mut self, gpu: &GpuState, logical_w: u32, logical_h: u32, buffer_scale: u32) {
        if logical_w == 0 || logical_h == 0 {
            return;
        }
        let s = buffer_scale.max(1);
        self.logical = (logical_w, logical_h);
        self.buffer_scale = s;
        self.config.width = logical_w * s;
        self.config.height = logical_h * s;
        self.surface.configure(&gpu.device, &self.config);
        self.needs_configure = false;
    }
}

pub struct GpuState {
    instance: wgpu::Instance,
    display_ptr: NonNull<c_void>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: TextureFormat,
    theme: ResolvedTheme,

    // background
    bg_pipeline: RenderPipeline,
    bg_layout: BindGroupLayout,
    bg_uniform: wgpu::Buffer,
    bg_sampler: wgpu::Sampler,
    bg_bind: BindGroup,
    bg_texture: Option<wgpu::Texture>,
    bg_size: (u32, u32),
    bg_bound: bool,

    // rounded rects
    rect_pipeline: RenderPipeline,
    rect_uniform: wgpu::Buffer,
    rect_bind: BindGroup,
    rect_instances: wgpu::Buffer,

    // text
    font_system: FontSystem,
    swash_cache: SwashCache,
    // Keeps glyph cache storage alive for viewport/atlas.
    _cache: Cache,
    viewport: Viewport,
    atlas: TextAtlas,
    text_renderer: TextRenderer,
}

impl GpuState {
    pub fn new(
        display_ptr: NonNull<c_void>,
        first_surface: &wl_surface::WlSurface,
        theme: ResolvedTheme,
    ) -> Result<(Self, RenderTarget), String> {
        let instance = wgpu::Instance::new(
            InstanceDescriptor::new_with_display_handle(Box::new(WaylandDisplay(display_ptr)))
                .with_env(),
        );
        let surface = create_wl_surface(&instance, display_ptr, first_surface)?;

        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .or_else(|_| {
            pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: true,
                ..Default::default()
            }))
        })
        .map_err(|e| format!("nenhum adapter wgpu compatível: {e}"))?;

        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))
            .map_err(|e| format!("request_device falhou: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        if caps.formats.is_empty() {
            return Err("superfície sem formatos wgpu".into());
        }
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let target = build_target(surface, &caps, format);

        // --- background pipeline ---
        let bg_shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("soberano-lock-bg"),
            source: ShaderSource::Wgsl(BG_WGSL.into()),
        });
        let bg_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("soberano-lock-bg-layout"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bg_uniform = device.create_buffer(&BufferDescriptor {
            label: Some("soberano-lock-bg-uniform"),
            size: std::mem::size_of::<BgUniform>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bg_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("soberano-lock-bg-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let placeholder = make_texture(&device, &queue, &[255, 255, 255, 255], 1, 1);
        let placeholder_view = placeholder.create_view(&Default::default());
        let bg_bind = make_bg_bind(&device, &bg_layout, &bg_uniform, &placeholder_view, &bg_sampler);

        let bg_pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("soberano-lock-bg-pl"),
            bind_group_layouts: &[Some(&bg_layout)],
            immediate_size: 0,
        });
        let bg_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("soberano-lock-bg-pipeline"),
            layout: Some(&bg_pipeline_layout),
            vertex: VertexState {
                module: &bg_shader,
                entry_point: Some("vs"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: &bg_shader,
                entry_point: Some("fs"),
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        // --- rounded rect pipeline ---
        let rect_shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("soberano-lock-rect"),
            source: ShaderSource::Wgsl(RECT_WGSL.into()),
        });
        let rect_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("soberano-lock-rect-layout"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let rect_uniform = device.create_buffer(&BufferDescriptor {
            label: Some("soberano-lock-rect-uniform"),
            size: std::mem::size_of::<RectUniform>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let rect_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("soberano-lock-rect-bind"),
            layout: &rect_layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: rect_uniform.as_entire_binding(),
            }],
        });
        let rect_instances = device.create_buffer(&BufferDescriptor {
            label: Some("soberano-lock-rect-instances"),
            size: (MAX_RECTS * RECT_STRIDE) as u64,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let rect_pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("soberano-lock-rect-pl"),
            bind_group_layouts: &[Some(&rect_layout)],
            immediate_size: 0,
        });
        let rect_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("soberano-lock-rect-pipeline"),
            layout: Some(&rect_pipeline_layout),
            vertex: VertexState {
                module: &rect_shader,
                entry_point: Some("vs_rect"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: RECT_STRIDE as u64,
                    step_mode: VertexStepMode::Instance,
                    attributes: &[
                        VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 0,
                            shader_location: 0,
                        },
                        VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 16,
                            shader_location: 1,
                        },
                        VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 32,
                            shader_location: 2,
                        },
                        VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 48,
                            shader_location: 3,
                        },
                    ],
                })],
            },
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: &rect_shader,
                entry_point: Some("fs_rect"),
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        // --- text ---
        let mut font_system = FontSystem::new();
        // Strip color-emoji bitmap fonts from the lockscreen's private font DB:
        // on Arch/CachyOS, Noto Color Emoji claims ASCII digits 0-9 (for keycap
        // sequences), which causes cosmic-text to render clock/date digits as
        // oversized dark bitmaps whenever a requested font weight isn't exact.
        let emoji_ids: Vec<_> = font_system
            .db()
            .faces()
            .filter(|f| {
                f.families.iter().any(|(name, _)| {
                    let lower = name.to_ascii_lowercase();
                    lower.contains("emoji") || lower.contains("twemoji")
                })
            })
            .map(|f| f.id)
            .collect();
        for id in emoji_ids {
            font_system.db_mut().remove_face(id);
        }
        let swash_cache = SwashCache::new();
        let cache = Cache::new(&device);
        let viewport = Viewport::new(&device, &cache);
        let mut atlas = TextAtlas::new(&device, &queue, &cache, format);
        let text_renderer =
            TextRenderer::new(&mut atlas, &device, MultisampleState::default(), None);

        let mut gpu = Self {
            instance,
            display_ptr,
            adapter,
            device,
            queue,
            format,
            theme,
            bg_pipeline,
            bg_layout,
            bg_uniform,
            bg_sampler,
            bg_bind,
            bg_texture: None,
            bg_size: (1, 1),
            bg_bound: false,
            rect_pipeline,
            rect_uniform,
            rect_bind,
            rect_instances,
            font_system,
            swash_cache,
            _cache: cache,
            viewport,
            atlas,
            text_renderer,
        };
        gpu.load_background_from_theme();
        Ok((gpu, target))
    }

    fn load_background_from_theme(&mut self) {
        let theme = self.theme.clone();
        if let crate::theme::Background::Image(path) = &theme.background {
            match image::open(path) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    let (w, h) = (rgba.width(), rgba.height());
                    self.set_texture(rgba.as_raw(), w, h);
                }
                Err(e) => {
                    log::error!("falha ao carregar fundo {}: {e}; usando palette.canvas", path.display());
                }
            }
        }
    }

    pub fn new_render_target(&self, wl_surface: &wl_surface::WlSurface) -> Result<RenderTarget, String> {
        let surface = create_wl_surface(&self.instance, self.display_ptr, wl_surface)?;
        let caps = surface.get_capabilities(&self.adapter);
        if !caps.formats.contains(&self.format) {
            return Err(format!(
                "formato {:?} não suportado por este output (disponíveis: {:?})",
                self.format, caps.formats
            ));
        }
        Ok(build_target(surface, &caps, self.format))
    }

    fn rebuild_bg_bind(&mut self, view: &wgpu::TextureView) {
        self.bg_bind = make_bg_bind(
            &self.device,
            &self.bg_layout,
            &self.bg_uniform,
            view,
            &self.bg_sampler,
        );
    }

    fn set_texture(&mut self, rgba: &[u8], width: u32, height: u32) {
        if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
            log::error!("frame de fundo inválido ({width}x{height}, {} bytes)", rgba.len());
            return;
        }
        let tex = make_texture(&self.device, &self.queue, rgba, width, height);
        let view = tex.create_view(&Default::default());
        self.rebuild_bg_bind(&view);
        self.bg_texture = Some(tex);
        self.bg_size = (width, height);
        self.bg_bound = true;
    }

    /// Uploads a decoded RGBA frame (video pipeline) into the background texture.
    pub fn upload_video_frame(&mut self, rgba: &[u8], width: u32, height: u32) {
        if self.bg_bound && self.bg_size == (width, height) {
            if let Some(tex) = &self.bg_texture {
                if rgba.len() >= (width * height * 4) as usize {
                    self.queue.write_texture(
                        TexelCopyTextureInfo {
                            texture: tex,
                            mip_level: 0,
                            origin: Origin3d::ZERO,
                            aspect: TextureAspect::All,
                        },
                        rgba,
                        TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(width * 4),
                            rows_per_image: Some(height),
                        },
                        Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                    );
                    return;
                }
            }
        }
        self.set_texture(rgba, width, height);
    }

    pub fn trim_atlas(&mut self) {
        self.atlas.trim();
    }

    pub fn render_output(
        &mut self,
        target: &mut RenderTarget,
        ui: &UiModel,
    ) -> Result<(), String> {
        if target.needs_configure {
            return Ok(());
        }
        let pw = target.config.width as f32;
        let ph = target.config.height as f32;
        if pw < 1.0 || ph < 1.0 {
            return Ok(());
        }
        let scale = {
            let (lw, lh) = target.logical_size();
            if lw == 0 || lh == 0 {
                1.0
            } else {
                pw / lw as f32
            }
        };
        let logical_w = pw / scale;
        let logical_h = ph / scale;
        let u = (logical_h / 1080.0).clamp(0.5, 3.0);
        let cfg = &self.theme.config;
        let pal = &self.theme.palette;

        // ---- background uniform ----
        let (cover_u, cover_v) = if self.bg_bound {
            if cfg.background.fit == "stretch" {
                (1.0, 1.0)
            } else {
                let img_aspect = self.bg_size.0 as f32 / self.bg_size.1.max(1) as f32;
                let vp_aspect = pw / ph;
                if vp_aspect > img_aspect {
                    (1.0, img_aspect / vp_aspect)
                } else {
                    (vp_aspect / img_aspect, 1.0)
                }
            }
        } else {
            (1.0, 1.0)
        };
        let ambient_on = cfg.motion.ambient && presets::has_ambient_motion(&cfg.layout.style);
        let anim_time = if ambient_on { ui.time_sec } else { 0.0 };
        let ambient_fx = if ambient_on {
            presets::ambient_fx_id(&cfg.layout.style)
        } else {
            0.0
        };
        let bg_uniform = BgUniform {
            cover: [cover_u, cover_v, if self.bg_bound { 1.0 } else { 0.0 }, 0.0],
            params: [
                cfg.background.blur * u * scale,
                cfg.background.grayscale,
                cfg.background.tint,
                cfg.background.dim,
            ],
            overlay: pal.overlay.to_linear(),
            canvas: pal.canvas.to_linear(),
            viewport: [pw, ph, 1.0 / pw, 1.0 / ph],
            accent: pal.accent.to_linear(),
            secondary: pal.secondary.to_linear(),
            fx: [
                presets::material_id(&cfg.layout.material),
                cfg.layout.material_strength,
                cfg.layout.vignette,
                cfg.layout.glow,
            ],
            anim: [anim_time, ui.entrance, ambient_fx, ui.typing_energy],
            interact: [ui.mouse_uv[0], ui.mouse_uv[1], ui.key_pulse, ui.error_flash],
        };
        self.queue
            .write_buffer(&self.bg_uniform, 0, bytemuck::bytes_of(&bg_uniform));
        let rect_uniform = RectUniform {
            viewport: [pw, ph, anim_time, ui.entrance],
            interact: [
                ui.mouse_uv[0] * pw,
                ui.mouse_uv[1] * ph,
                ui.key_pulse,
                ui.typing_energy,
            ],
        };
        self.queue
            .write_buffer(&self.rect_uniform, 0, bytemuck::bytes_of(&rect_uniform));

        let shake = ui.shake_ref_px * u;
        let par_x = if ambient_on {
            -(ui.mouse_uv[0] - 0.5) * 14.0 * u
        } else {
            0.0
        };
        let par_y = if ambient_on {
            -(ui.mouse_uv[1] - 0.5) * 10.0 * u
        } else {
            0.0
        };
        let lift_y = (1.0 - ui.entrance) * 20.0 * u + par_y;
        let mut rects: Vec<RectInstance> = Vec::with_capacity(36);
        let mut specs: Vec<TextSpec> = Vec::with_capacity(12);

        let clock_align = parse_align(&cfg.layout.clock_align);
        let auth_align = parse_align(&cfg.layout.auth_align);
        let pcfg = &cfg.password;
        let field_w = pcfg.width * u;
        let field_h = pcfg.height * u;
        let field_radius = if pcfg.radius >= 999.0 {
            field_h * 0.5
        } else {
            pcfg.radius * u
        };

        // Compute anchor positions cleanly across all aspect ratios (16:9, 16:10, 21:9, 4:3)
        let style = cfg.layout.style.as_str();
        let (clock_x, clock_y, date_x, date_y, user_x, user_y, field_cx, field_cy, status_x, status_y, status_align, hint_x, hint_align) =
            compute_layout_anchors(
                style,
                cfg,
                logical_w,
                logical_h,
                u,
                field_w,
                shake,
                auth_align,
            );

        // ---- structural theme chrome (cards, sidebars, rings, brackets, dividers, glows) ----
        let no_par_x = matches!(style, "swiss-sidebar" | "stealth-strip" | "blueprint-cad");
        let fx_x = if no_par_x { 0.0 } else { par_x };
        let fx_y = if no_par_x { (1.0 - ui.entrance) * 18.0 * u } else { lift_y };
        let clock_x = clock_x + fx_x;
        let date_x = date_x + fx_x;
        let user_x = user_x + fx_x;
        let field_cx = field_cx + fx_x;
        let status_x = status_x + fx_x;

        compose_layout_chrome(
            style,
            &self.theme,
            logical_w,
            logical_h,
            u,
            scale,
            anim_time,
            ui.entrance,
            ui.typing_energy,
            clock_x,
            clock_y + fx_y,
            date_y + fx_y,
            user_x,
            user_y + fx_y,
            field_cx,
            field_cy + fx_y,
            field_w,
            field_h,
            &mut rects,
            &mut specs,
        );

        // ---- password field + tactile keystroke halo + live charge / PAM wave ----
        let border_color = match &ui.status {
            Some((_, UiTone::Error)) => pal.error,
            Some((_, UiTone::Accent)) => pal.field_border_focus,
            _ if !ui.input_placeholder || ui.key_pulse > 0.01 => pal.field_border_focus,
            _ => pal.field_border,
        };
        if ui.key_pulse > 0.01 || ui.typing_energy > 0.02 {
            let halo_a = (ui.key_pulse * 0.42 + ui.typing_energy * 0.22).min(0.65);
            let pad = (16.0 + ui.key_pulse * 14.0) * u;
            push_rect(
                &mut rects,
                (field_cx - field_w * 0.5 - pad) * scale,
                (field_cy + fx_y - field_h * 0.5 - pad) * scale,
                (field_w + pad * 2.0) * scale,
                (field_h + pad * 2.0) * scale,
                0.0,
                0.0,
                KIND_GLOW,
                0.0,
                with_alpha(border_color.to_linear(), halo_a),
                border_color.to_linear(),
            );
        }
        let (input_kind, input_extra) = match cfg.layout.input_style.as_str() {
            "glass" => (KIND_GLASS, 0.0),
            "chamfer" => (KIND_CHAMFER, 0.0),
            "underline" => (KIND_UNDERLINE, 0.0),
            "engraved" => (KIND_ENGRAVED, 4.5 * u * scale),
            "scanline" => (KIND_TECH, if cfg.layout.material == "grid" { 1.0 } else { 0.0 }),
            _ => (KIND_RECT, 0.0),
        };
        let pw_bw = ((pcfg.border_width + ui.key_pulse * 1.15) * u * scale).max(1.0);
        push_rect(
            &mut rects,
            (field_cx - field_w * 0.5) * scale,
            (field_cy + fx_y - field_h * 0.5) * scale,
            field_w * scale,
            field_h * scale,
            field_radius * scale,
            pw_bw,
            input_kind,
            input_extra,
            pal.field_bg.to_linear(),
            border_color.to_linear(),
        );
        // Sleek bottom activity/charge bar inside password box (grows as you type, scans while checking PAM)
        let bar_y = field_cy + fx_y + field_h * 0.5 - 3.5 * u;
        let bar_inset = (field_radius * 0.65).min(field_w * 0.20).max(8.0 * u);
        let bar_span = (field_w - bar_inset * 2.0).max(20.0 * u);
        if ui.checking {
            let scan_w = bar_span * 0.34;
            let osc = 0.5 + 0.5 * (anim_time * 5.2).sin();
            let sx = (field_cx - bar_span * 0.5) + osc * (bar_span - scan_w);
            push_rect(
                &mut rects,
                sx * scale,
                bar_y * scale,
                scan_w * scale,
                (2.6 * u * scale).max(1.5),
                2.0 * scale,
                0.0,
                KIND_RECT,
                0.0,
                pal.accent.to_linear(),
                pal.accent.to_linear(),
            );
        } else if ui.pw_len > 0 {
            let frac = (ui.pw_len as f32 / 14.0).clamp(0.08, 1.0);
            let cw = bar_span * frac;
            let ca = (0.58 + ui.key_pulse * 0.42).min(1.0);
            push_rect(
                &mut rects,
                (field_cx - cw * 0.5) * scale,
                bar_y * scale,
                cw * scale,
                (2.4 * u * scale).max(1.5),
                2.0 * scale,
                0.0,
                KIND_RECT,
                0.0,
                with_alpha(pal.accent.to_linear(), ca),
                pal.accent.to_linear(),
            );
        }

        // ---- caps lock pill ----
        let caps_text = "Caps Lock ativado";
        let caps_size = 13.0 * u;
        let caps_pill_w = 196.0 * u;
        let caps_pill_h = 28.0 * u;
        let caps_cy = field_cy + fx_y + field_h * 0.5 + 24.0 * u;
        if ui.caps {
            let mut fill = pal.warning.to_linear();
            fill[3] *= 0.16;
            let mut border = pal.warning.to_linear();
            border[3] *= 0.55;
            let caps_r = if field_radius < 2.0 { 0.0 } else { caps_pill_h * 0.5 };
            push_rect(
                &mut rects,
                (field_cx - caps_pill_w * 0.5) * scale,
                (caps_cy - caps_pill_h * 0.5) * scale,
                caps_pill_w * scale,
                caps_pill_h * scale,
                caps_r * scale,
                (1.0 * u * scale).max(1.0),
                KIND_RECT,
                0.0,
                fill,
                border,
            );
        }

        // ---- greeter profile / session selector pills (layout-aware across all 23 themes) ----
        if !ui.profile_pills.is_empty() {
            let labels: Vec<String> = ui.profile_pills.iter().map(|p| p.label.clone()).collect();
            let hit_rects = compute_profile_dock(style, cfg, logical_w, logical_h, &labels);
            let pill_kind = match cfg.layout.input_style.as_str() {
                "glass" => KIND_GLASS,
                "chamfer" => KIND_CHAMFER,
                "engraved" => KIND_ENGRAVED,
                _ => KIND_RECT,
            };
            let pill_extra = if pill_kind == KIND_ENGRAVED {
                3.5 * u * scale
            } else {
                0.0
            };
            let pill_radius_base = if pcfg.radius >= 999.0 {
                999.0
            } else if pcfg.radius <= 2.0 {
                pcfg.radius * u
            } else {
                pcfg.radius.min(12.0) * u
            };

            // Subtle translucent dock backing behind multi-pill bar on open-background zones
            if hit_rects.len() > 1 && style != "baphomet-altar" {
                let min_x = hit_rects.iter().map(|r| r.x).fold(f32::INFINITY, f32::min);
                let min_y = hit_rects.iter().map(|r| r.y).fold(f32::INFINITY, f32::min);
                let max_x = hit_rects.iter().map(|r| r.x + r.w).fold(f32::NEG_INFINITY, f32::max);
                let max_y = hit_rects.iter().map(|r| r.y + r.h).fold(f32::NEG_INFINITY, f32::max);
                let pad = 6.0 * u;
                let bx = min_x - pad;
                let by = min_y - pad;
                let bw = (max_x - min_x) + pad * 2.0;
                let bh = (max_y - min_y) + pad * 2.0;
                let is_multi_row = (max_y - min_y) > hit_rects[0].h * 1.4;
                let dock_r = if is_multi_row {
                    (pill_radius_base.min(12.0 * u) + 3.0 * u).min(16.0 * u)
                } else if pill_radius_base >= 999.0 {
                    bh * 0.5
                } else {
                    (pill_radius_base + 3.0 * u).min(bh * 0.5)
                };
                push_rect(
                    &mut rects,
                    bx * scale,
                    by * scale,
                    bw * scale,
                    bh * scale,
                    dock_r * scale,
                    (1.0 * u * scale).max(1.0),
                    if pill_kind == KIND_CHAMFER { KIND_CHAMFER } else { KIND_GLASS },
                    0.0,
                    with_alpha(pal.card_bg.to_linear(), 0.72),
                    with_alpha(pal.card_border.to_linear(), 0.48),
                );
            }

            let pill_font_size = if style == "baphomet-altar" && hit_rects.len() >= 3 {
                11.2 * u
            } else {
                12.4 * u
            };

            for hr in &hit_rects {
                let pill = &ui.profile_pills[hr.index];
                let pr = if pill_radius_base >= 999.0 {
                    hr.h * 0.5
                } else {
                    pill_radius_base.min(hr.h * 0.5)
                };
                let (fill, border, bw, txt_color) = if pill.active {
                    (
                        with_alpha(pal.accent.to_linear(), 0.28),
                        pal.accent.to_linear(),
                        (1.8 * u * scale).max(1.2),
                        pal.clock,
                    )
                } else if pill.hovered {
                    (
                        with_alpha(pal.accent.to_linear(), 0.14),
                        with_alpha(pal.accent.to_linear(), 0.72),
                        (1.3 * u * scale).max(1.0),
                        pal.user,
                    )
                } else {
                    (
                        with_alpha(pal.field_bg.to_linear(), 0.58),
                        with_alpha(pal.field_border.to_linear(), 0.42),
                        (1.0 * u * scale).max(1.0),
                        pal.hint,
                    )
                };

                if pill.active {
                    let gpad = 8.0 * u;
                    push_rect(
                        &mut rects,
                        (hr.x - gpad) * scale,
                        (hr.y - gpad) * scale,
                        (hr.w + gpad * 2.0) * scale,
                        (hr.h + gpad * 2.0) * scale,
                        0.0,
                        0.0,
                        KIND_GLOW,
                        0.0,
                        with_alpha(pal.accent.to_linear(), 0.26),
                        pal.accent.to_linear(),
                    );
                }

                push_rect(
                    &mut rects,
                    hr.x * scale,
                    hr.y * scale,
                    hr.w * scale,
                    hr.h * scale,
                    pr * scale,
                    bw,
                    pill_kind,
                    pill_extra,
                    fill,
                    border,
                );

                // Crisp accent indicator bar along bottom of active pill
                if pill.active {
                    let ind_w = (hr.w * 0.42).max(20.0 * u);
                    push_rect(
                        &mut rects,
                        (hr.x + (hr.w - ind_w) * 0.5) * scale,
                        (hr.y + hr.h - 2.6 * u) * scale,
                        ind_w * scale,
                        (2.4 * u * scale).max(1.5),
                        1.5 * scale,
                        0.0,
                        KIND_RECT,
                        0.0,
                        pal.accent.to_linear(),
                        pal.accent.to_linear(),
                    );
                }

                let (fitted_label, fitted_size) =
                    fit_pill_label(&pill.label.to_uppercase(), hr.w, pill_font_size, u);
                specs.push(TextSpec {
                    text: fitted_label,
                    font: self.theme.font_ui.clone(),
                    size: fitted_size,
                    weight: if pill.active { 700 } else { 500 },
                    tracking: 0.06,
                    color: Color([
                        txt_color.0[0],
                        txt_color.0[1],
                        txt_color.0[2],
                        ((txt_color.0[3] as f32) * ui.entrance).round().clamp(0.0, 255.0) as u8,
                    ]),
                    x: hr.x + hr.w * 0.5,
                    cy: hr.y + hr.h * 0.5 - (if pill.active { 0.8 * u } else { 0.0 }),
                    align: Align::Center,
                });
            }
        }

        if !rects.is_empty() {
            let count = rects.len().min(MAX_RECTS);
            let bytes: &[u8] = bytemuck::cast_slice(&rects[..count]);
            self.queue.write_buffer(&self.rect_instances, 0, bytes);
        }

        // ---- text specs ----
        let fade_color = |c: Color| -> Color {
            let a = ((c.0[3] as f32) * ui.entrance).round().clamp(0.0, 255.0) as u8;
            Color([c.0[0], c.0[1], c.0[2], a])
        };
        specs.push(TextSpec {
            text: ui.clock.clone(),
            font: self.theme.font_clock.clone(),
            size: cfg.clock.size * u,
            weight: cfg.typography.clock_weight,
            tracking: cfg.typography.clock_tracking,
            color: fade_color(pal.clock),
            x: clock_x,
            cy: clock_y + fx_y,
            align: clock_align,
        });
        if !ui.date.is_empty() {
            let text = if cfg.date.uppercase {
                ui.date.to_uppercase()
            } else {
                ui.date.clone()
            };
            specs.push(TextSpec {
                text,
                font: self.theme.font_ui.clone(),
                size: cfg.date.size * u,
                weight: cfg.typography.ui_weight,
                tracking: cfg.typography.date_tracking,
                color: fade_color(pal.date),
                x: date_x,
                cy: date_y + fx_y,
                align: clock_align,
            });
        }
        if cfg.user.show && !ui.user.is_empty() {
            let user_label = if style == "retro-tty" {
                format!("{}@soberano:~$", ui.user)
            } else {
                ui.user.to_uppercase()
            };
            specs.push(TextSpec {
                text: user_label,
                font: self.theme.font_ui.clone(),
                size: cfg.user.size * u,
                weight: cfg.typography.ui_weight,
                tracking: cfg.typography.user_tracking,
                color: fade_color(pal.user),
                x: user_x,
                cy: user_y + fx_y,
                align: auth_align,
            });
        }
        if !ui.input.is_empty() {
            let (color, size, tracking) = if ui.input_placeholder {
                (pal.placeholder, pcfg.input_size * 0.62 * u, 0.04)
            } else {
                (pal.input, pcfg.input_size * u, 0.24)
            };
            specs.push(TextSpec {
                text: ui.input.clone(),
                font: self.theme.font_ui.clone(),
                size,
                weight: cfg.typography.ui_weight,
                tracking,
                color: fade_color(color),
                x: field_cx,
                cy: field_cy + fx_y,
                align: Align::Center,
            });
        }
        if let Some((text, tone)) = &ui.status {
            if !text.is_empty() {
                let color = match tone {
                    UiTone::Accent => pal.accent,
                    UiTone::Error => pal.error,
                    UiTone::Warning => pal.warning,
                };
                specs.push(TextSpec {
                    text: text.clone(),
                    font: self.theme.font_ui.clone(),
                    size: cfg.status.size * u,
                    weight: cfg.typography.ui_weight,
                    tracking: 0.05,
                    color: fade_color(color),
                    x: status_x,
                    cy: status_y + fx_y,
                    align: status_align,
                });
            }
        }
        if ui.caps {
            specs.push(TextSpec {
                text: caps_text.to_string(),
                font: self.theme.font_ui.clone(),
                size: caps_size,
                weight: cfg.typography.ui_weight,
                tracking: 0.08,
                color: fade_color(pal.warning),
                x: field_cx,
                cy: caps_cy,
                align: Align::Center,
            });
        }
        if cfg.hint.show {
            if let Some(hint) = &ui.hint {
                if !hint.is_empty() {
                    specs.push(TextSpec {
                        text: hint.clone(),
                        font: self.theme.font_ui.clone(),
                        size: cfg.hint.size * u,
                        weight: cfg.typography.ui_weight,
                        tracking: 0.04,
                        color: fade_color(pal.hint),
                        x: hint_x,
                        cy: cfg.hint.y * logical_h,
                        align: hint_align,
                    });
                }
            }
        }

        // ---- acquire frame ----
        let frame = match target.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(f) => f,
            CurrentSurfaceTexture::Suboptimal(_) => {
                let (lw, lh) = target.logical;
                let bs = target.buffer_scale;
                target.configure(self, lw, lh, bs);
                return Ok(());
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(()),
            CurrentSurfaceTexture::Outdated => {
                let (lw, lh) = target.logical;
                let bs = target.buffer_scale;
                target.configure(self, lw, lh, bs);
                return Ok(());
            }
            CurrentSurfaceTexture::Lost => return Err("superfície wgpu perdida".into()),
            CurrentSurfaceTexture::Validation => return Err("erro de validação wgpu".into()),
        };

        // ---- prepare text ----
        self.viewport.update(
            &self.queue,
            Resolution {
                width: target.config.width,
                height: target.config.height,
            },
        );
        let prepared = self.prepare_text(&specs, pw, ph, scale);
        {
            let areas: Vec<TextArea> = prepared
                .iter()
                .map(|p| TextArea {
                    buffer: &p.buffer,
                    left: p.left,
                    top: p.top,
                    scale: 1.0,
                    bounds: TextBounds::default(),
                    default_color: p.color.to_glyphon(),
                    custom_glyphs: &[],
                })
                .collect();
            self.text_renderer
                .prepare(
                    &self.device,
                    &self.queue,
                    &mut self.font_system,
                    &mut self.atlas,
                    &self.viewport,
                    areas,
                    &mut self.swash_cache,
                )
                .map_err(|e| format!("glyphon prepare: {e}"))?;
        }

        // ---- draw ----
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor { label: Some("soberano-lock-frame") });
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("soberano-lock-pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(wgpu::Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.bg_pipeline);
            pass.set_bind_group(0, &self.bg_bind, &[]);
            pass.draw(0..3, 0..1);
            if !rects.is_empty() {
                let count = rects.len().min(MAX_RECTS) as u32;
                pass.set_pipeline(&self.rect_pipeline);
                pass.set_bind_group(0, &self.rect_bind, &[]);
                pass.set_vertex_buffer(0, self.rect_instances.slice(..));
                pass.draw(0..6, 0..count);
            }
            self.text_renderer
                .render(&self.atlas, &self.viewport, &mut pass)
                .map_err(|e| format!("glyphon render: {e}"))?;
        }
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
        Ok(())
    }

    fn prepare_text(
        &mut self,
        specs: &[TextSpec],
        view_w: f32,
        _view_h: f32,
        scale: f32,
    ) -> Vec<PreparedText> {
        let mut out = Vec::with_capacity(specs.len());
        for spec in specs {
            if spec.text.is_empty() || spec.size <= 0.0 {
                continue;
            }
            let px = spec.size * scale;
            let line_h = px * 1.28;
            let metrics = Metrics::new(px, line_h);
            let mut buffer = Buffer::new(&mut self.font_system, metrics);
            buffer.set_wrap(Wrap::None);
            let anchor_x = spec.x * scale;
            let (left, width) = match spec.align {
                Align::Left => {
                    let l = anchor_x.clamp(0.0, (view_w - 8.0).max(0.0));
                    (l, (view_w - l).max(8.0))
                }
                Align::Right => {
                    let r = anchor_x.clamp(8.0, view_w.max(8.0));
                    (0.0, r)
                }
                _ => {
                    let half = anchor_x.min(view_w - anchor_x).max(1.0).min(view_w * 0.5);
                    ((anchor_x - half).clamp(0.0, view_w), (half * 2.0).max(8.0))
                }
            };
            buffer.set_size(Some(width), Some(line_h * 2.0));
            let resolved_weight = resolve_family_weight(&self.font_system, &spec.font, spec.weight);
            let attrs = Attrs::new()
                .family(Family::Name(&spec.font))
                .weight(Weight(resolved_weight))
                .letter_spacing(spec.tracking);
            buffer.set_text(
                &spec.text,
                &attrs,
                Shaping::Advanced,
                Some(spec.align),
            );
            buffer.shape_until_scroll(&mut self.font_system, false);
            let top = spec.cy * scale - line_h * 0.5;
            out.push(PreparedText {
                buffer,
                left,
                top,
                color: spec.color,
            });
        }
        out
    }
}

struct TextSpec {
    text: String,
    font: String,
    size: f32,
    weight: u16,
    tracking: f32,
    color: Color,
    x: f32,
    cy: f32,
    align: Align,
}

struct PreparedText {
    buffer: Buffer,
    left: f32,
    top: f32,
    color: Color,
}

fn parse_align(s: &str) -> Align {
    match s {
        "left" => Align::Left,
        "right" => Align::Right,
        _ => Align::Center,
    }
}

/// Snaps `desired` CSS weight (`1..=1000`) to the closest available face weight
/// inside `family_name`, preventing cosmic-text from jumping to an unrelated
/// fallback font when a family only provides Regular (400) and Bold (700).
fn resolve_family_weight(font_system: &FontSystem, family_name: &str, desired: u16) -> u16 {
    let target = desired.clamp(1, 1000);
    let mut best: Option<(u16, u16)> = None;
    for face in font_system.db().faces() {
        let matches_family = face
            .families
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(family_name));
        if !matches_family {
            continue;
        }
        let w = face.weight.0;
        let diff = w.abs_diff(target);
        if best.is_none_or(|(bd, _)| diff < bd) {
            best = Some((diff, w));
        }
    }
    best.map(|(_, w)| w).unwrap_or(target)
}

#[allow(clippy::too_many_arguments)]
fn push_rect(
    rects: &mut Vec<RectInstance>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    border_width: f32,
    kind: f32,
    extra: f32,
    fill: [f32; 4],
    border: [f32; 4],
) {
    if rects.len() >= MAX_RECTS || w <= 0.0 || h <= 0.0 {
        return;
    }
    rects.push(RectInstance {
        rect: [x, y, w, h],
        params: [radius, border_width, kind, extra],
        fill,
        border,
    });
}

fn with_alpha(mut rgba: [f32; 4], mult: f32) -> [f32; 4] {
    rgba[3] = (rgba[3] * mult).clamp(0.0, 1.0);
    rgba
}

/// Fits a pill label cleanly inside `pill_w` by scaling font size slightly before
/// falling back to clean ellipsis truncation so glyphs never cross pill borders.
pub fn fit_pill_label(upper: &str, pill_w: f32, base_size: f32, u: f32) -> (String, f32) {
    let inner_w = (pill_w - 16.0 * u).max(32.0 * u);
    let chars = upper.chars().count() as f32;
    if chars <= 0.0 {
        return (String::new(), base_size);
    }
    let char_factor = 0.68; // conservative uppercase + tracking glyph width ratio
    let est_w = chars * base_size * char_factor;
    if est_w <= inner_w {
        return (upper.to_string(), base_size);
    }
    let min_size = (9.2 * u).min(base_size);
    let scaled = (base_size * (inner_w / est_w)).clamp(min_size, base_size);
    if chars * scaled * char_factor <= inner_w + 1.0 {
        return (upper.to_string(), scaled);
    }
    let max_chars = ((inner_w / (scaled * char_factor)).floor() as usize).max(4);
    let mut clipped: String = upper.chars().take(max_chars.saturating_sub(1)).collect();
    clipped = clipped.trim_end().to_string();
    clipped.push('…');
    (clipped, scaled)
}

/// Computes exact logical-pixel rectangles for the Greeter's profile/session pills
/// tailored to each of the 23 Soberano layout architectures so pills NEVER collide
/// with clocks, auth cards, pillars, sidebars, radar scopes, or perimeter frames.
pub fn compute_profile_dock(
    style: &str,
    cfg: &crate::theme::Config,
    lw: f32,
    lh: f32,
    labels: &[String],
) -> Vec<ProfileHitRect> {
    if labels.is_empty() || lw < 1.0 || lh < 1.0 {
        return Vec::new();
    }
    let u = (lh / 1080.0).clamp(0.5, 3.0);
    let field_w = cfg.password.width * u;

    // Anchor spec per layout: (anchor_x, center_y, align, max_total_w)
    // align: -1 = left-anchored at anchor_x, 0 = centered at anchor_x, +1 = right-anchored at anchor_x
    let (anchor_x, mut cy, align_mode, max_total_w): (f32, f32, i8, f32) = match style {
        "velvet-card" => (lw * 0.50, lh * 0.072, 0, lw * 0.72),
        "aurora-dual" => (lw * 0.50, lh * 0.242, 0, lw * 0.74),
        "sakura-corner" => (lw * 0.045, lh * 0.072, -1, lw * 0.44),
        "rog-deck" => (lw * 0.045, lh * 0.855, -1, lw * 0.54),
        "swiss-sidebar" => {
            let side_w = (lw * 0.37)
                .max(cfg.user.x * lw + field_w + 56.0 * u)
                .min(lw * 0.52);
            let right_cx = side_w + (lw - side_w) * 0.50;
            (right_cx, lh * 0.885, 0, (lw - side_w - 64.0 * u).max(260.0 * u))
        }
        "archipelago-islands" => (lw * 0.045, lh * 0.855, -1, lw * 0.52),
        "macos-dock" => (lw * 0.50, lh * 0.655, 0, lw * 0.68),
        "stealth-strip" => (lw * 0.055, lh * 0.072, -1, lw * 0.56),
        "blueprint-cad" => (lw - 46.0 * u, lh * 0.095, 1, lw * 0.54),
        "baphomet-altar" => {
            // Fits strictly inside the central monumental pillar between divider (0.50) and user (0.68)
            let pillar_inner_w = (field_w + 92.0 * u).min(lw * 0.44);
            (lw * 0.50, lh * 0.585, 0, pillar_inner_w)
        }
        "sonar-radar" => (lw * 0.045, lh * 0.855, -1, lw * 0.50),
        "origami-fold" => {
            let wing_w = (lw * 0.37).max(field_w + 100.0 * u).min(lw * 0.46);
            let avail_left = (lw - wing_w - 110.0 * u).max(260.0 * u);
            (cfg.clock.x * lw, lh * 0.805, -1, avail_left)
        }
        "biolum-dome" => (lw * 0.50, lh * 0.068, 0, lw * 0.72),
        "cyber-hud" => (lw * 0.50, lh * 0.882, 0, lw * 0.76),
        "frost-glass" | "tape-cassette" => (lw * 0.50, lh * 0.855, 0, lw * 0.74),
        // nordic-card, zen-split, everforest-sanctuary, crimson-eclipse, retro-tty,
        // portal-ring, chronos-astrolabe, classic
        _ => (lw * 0.50, lh * 0.870, 0, lw * 0.74),
    };

    let n = labels.len();
    let gap = (if style == "baphomet-altar" { 7.0 } else { 9.0 }) * u;
    let base_h = (if style == "baphomet-altar" { 34.0 } else { 36.0 }) * u;

    // Proportional widths based on label character length, clamped cleanly
    let ideal_widths: Vec<f32> = labels
        .iter()
        .map(|lbl| {
            let chars = lbl.chars().count() as f32;
            (chars * 8.8 + 34.0).clamp(96.0, 232.0) * u
        })
        .collect();

    let total_gaps_1row = gap * (n.saturating_sub(1) as f32);
    let raw_sum: f32 = ideal_widths.iter().sum();
    let single_row_ratio = if raw_sum > 0.0 {
        (max_total_w - total_gaps_1row) / raw_sum
    } else {
        1.0
    };

    let margin = 16.0 * u;

    // When 3+ multi-user labels would get crushed horizontally inside a narrow container
    // (e.g. baphomet-altar central stele or sakura-corner), wrap cleanly into a balanced 2-row grid!
    let use_two_rows = n >= 3 && single_row_ratio < 0.78;
    if use_two_rows {
        let cols = n.div_ceil(2);
        let row_gap = 7.0 * u;
        let h = (base_h - 3.0 * u).max(28.0 * u);
        if style == "sakura-corner" || style == "velvet-card" || style == "biolum-dome" || style == "stealth-strip" {
            cy = cy.max(margin + h + row_gap * 0.5 + 10.0 * u);
        }
        let col_gap_total = gap * (cols.saturating_sub(1) as f32);
        let cell_w = ((max_total_w - col_gap_total) / cols as f32).clamp(96.0 * u, 224.0 * u);
        let grid_w = cell_w * cols as f32 + col_gap_total;
        let grid_h = h * 2.0 + row_gap;
        let start_x = match align_mode {
            -1 => anchor_x,
            1 => anchor_x - grid_w,
            _ => anchor_x - grid_w * 0.5,
        }
        .clamp(margin, (lw - margin - grid_w).max(margin));
        let start_y = (cy - grid_h * 0.5).clamp(margin, (lh - margin - grid_h).max(margin));

        let mut out = Vec::with_capacity(n);
        for index in 0..n {
            let row = index / cols;
            let col = index % cols;
            // Center an incomplete second row symmetrically for centered layouts
            let row_items = if row == 0 { cols } else { n - cols };
            let row_w = cell_w * row_items as f32 + gap * (row_items.saturating_sub(1) as f32);
            let row_x = match align_mode {
                -1 => start_x,
                1 => start_x + (grid_w - row_w),
                _ => start_x + (grid_w - row_w) * 0.5,
            };
            let x = row_x + col as f32 * (cell_w + gap);
            let y = start_y + row as f32 * (h + row_gap);
            out.push(ProfileHitRect { x, y, w: cell_w, h, index });
        }
        return out;
    }

    let mut widths = ideal_widths;
    let avail_for_pills = (max_total_w - total_gaps_1row).max(60.0 * u * n as f32);
    if raw_sum > avail_for_pills && raw_sum > 0.0 {
        let ratio = avail_for_pills / raw_sum;
        for w in &mut widths {
            *w = (*w * ratio).max(60.0 * u);
        }
    }

    let final_total: f32 = widths.iter().sum::<f32>() + total_gaps_1row;
    let mut x = match align_mode {
        -1 => anchor_x,
        1 => anchor_x - final_total,
        _ => anchor_x - final_total * 0.5,
    };
    x = x.clamp(margin, (lw - margin - final_total).max(margin));
    let y = (cy - base_h * 0.5).clamp(margin, (lh - margin - base_h).max(margin));

    let mut out = Vec::with_capacity(n);
    for (index, w) in widths.into_iter().enumerate() {
        out.push(ProfileHitRect {
            x,
            y,
            w,
            h: base_h,
            index,
        });
        x += w + gap;
    }
    out
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn compute_layout_anchors(
    style: &str,
    cfg: &crate::theme::Config,
    lw: f32,
    lh: f32,
    u: f32,
    field_w: f32,
    shake: f32,
    auth_align: Align,
) -> (f32, f32, f32, f32, f32, f32, f32, f32, f32, f32, Align, f32, Align) {
    let mut clock_x = cfg.clock.x * lw;
    let clock_y = cfg.clock.y * lh;
    let mut date_x = cfg.date.x * lw;
    let date_y = cfg.date.y * lh;
    let mut user_x = cfg.user.x * lw + shake;
    let user_y = cfg.user.y * lh;
    let mut field_cx = match auth_align {
        Align::Left => user_x + field_w * 0.5,
        Align::Right => user_x - field_w * 0.5,
        _ => cfg.password.x * lw + shake,
    };
    let field_cy = cfg.password.y * lh;
    let mut status_x = match auth_align {
        Align::Left => user_x,
        Align::Right => user_x,
        _ => cfg.status.x * lw + shake,
    };
    let status_y = cfg.status.y * lh;
    let mut status_align = auth_align;
    let mut hint_x = cfg.hint.x * lw;
    let mut hint_align = Align::Center;

    match style {
        "zen-split" => {
            let seam = lw * 0.50;
            clock_x = seam - 46.0 * u;
            date_x = seam - 46.0 * u;
            user_x = seam + 46.0 * u + shake;
            field_cx = user_x + field_w * 0.5;
            status_x = user_x;
        }
        "tape-cassette" => {
            let deck_w = (790.0 * u).min(lw * 0.88);
            let left_cx = lw * 0.50 - deck_w * 0.255;
            let right_cx = lw * 0.50 + deck_w * 0.245;
            clock_x = left_cx;
            date_x = left_cx;
            user_x = right_cx + shake;
            field_cx = right_cx + shake;
            status_x = right_cx + shake;
        }
        "blueprint-cad" => {
            let block_w = (field_w + 64.0 * u).min(lw * 0.44);
            let block_right = lw - 44.0 * u;
            let block_left = block_right - block_w;
            user_x = block_left + 32.0 * u + shake;
            field_cx = user_x + field_w * 0.5;
            status_x = user_x;
            hint_x = 46.0 * u;
            hint_align = Align::Left;
        }
        "swiss-sidebar" => {
            hint_x = cfg.clock.x * lw;
            hint_align = Align::Left;
        }
        "stealth-strip" => {
            status_x = lw * 0.93;
            status_align = Align::Right;
        }
        _ => {}
    }

    (
        clock_x,
        clock_y,
        date_x,
        date_y,
        user_x,
        user_y,
        field_cx,
        field_cy,
        status_x,
        status_y,
        status_align,
        hint_x,
        hint_align,
    )
}

#[allow(clippy::too_many_arguments)]
fn push_corner_brackets(
    rects: &mut Vec<RectInstance>,
    lw: f32,
    lh: f32,
    margin: f32,
    arm: f32,
    thick: f32,
    scale: f32,
    color: [f32; 4],
) {
    let corners = [
        (margin, margin, 1.0_f32, 1.0_f32),
        (lw - margin, margin, -1.0, 1.0),
        (margin, lh - margin, 1.0, -1.0),
        (lw - margin, lh - margin, -1.0, -1.0),
    ];
    for (cx, cy, dx, dy) in corners {
        let hx = if dx > 0.0 { cx } else { cx - arm };
        let hy = if dy > 0.0 { cy } else { cy - thick };
        let vx = if dx > 0.0 { cx } else { cx - thick };
        let vy = if dy > 0.0 { cy } else { cy - arm };
        push_rect(rects, hx * scale, hy * scale, arm * scale, thick * scale, 0.0, 0.0, KIND_RECT, 0.0, color, color);
        push_rect(rects, vx * scale, vy * scale, thick * scale, arm * scale, 0.0, 0.0, KIND_RECT, 0.0, color, color);
    }
}

#[allow(clippy::too_many_arguments)]
fn compose_layout_chrome(
    style: &str,
    theme: &ResolvedTheme,
    lw: f32,
    lh: f32,
    u: f32,
    scale: f32,
    time_sec: f32,
    entrance: f32,
    typing_energy: f32,
    clock_x: f32,
    clock_y: f32,
    date_y: f32,
    user_x: f32,
    user_y: f32,
    field_cx: f32,
    field_cy: f32,
    field_w: f32,
    field_h: f32,
    rects: &mut Vec<RectInstance>,
    specs: &mut Vec<TextSpec>,
) {
    let cfg = &theme.config;
    let pal = &theme.palette;
    let card_bg = pal.card_bg.to_linear();
    let card_border = pal.card_border.to_linear();
    let accent = pal.accent.to_linear();
    let secondary = pal.secondary.to_linear();
    let glow_col = with_alpha(pal.glow.to_linear(), cfg.layout.glow.max(0.25));
    let badge = cfg.layout.badge.trim();

    let badge_color = Color([
        pal.accent.0[0],
        pal.accent.0[1],
        pal.accent.0[2],
        ((pal.accent.0[3] as f32) * entrance).round().clamp(0.0, 255.0) as u8,
    ]);
    let push_badge = |specs: &mut Vec<TextSpec>, x: f32, y: f32, align: Align| {
        if !badge.is_empty() {
            specs.push(TextSpec {
                text: badge.to_string(),
                font: theme.font_ui.clone(),
                size: 11.5 * u,
                weight: 600,
                tracking: 0.24,
                color: badge_color,
                x,
                cy: y,
                align,
            });
        }
    };

    match style {
        "classic" => {}

        "nordic-card" => {
            // Scandinavian twin horizon hairlines flanking top floating clock
            let hy = date_y + 24.0 * u;
            push_rect(rects, (clock_x - 168.0 * u) * scale, hy * scale, 118.0 * u * scale, (1.5 * u * scale).max(1.0), 1.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.45), accent);
            push_rect(rects, (clock_x + 50.0 * u) * scale, hy * scale, 118.0 * u * scale, (1.5 * u * scale).max(1.0), 1.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.45), accent);
            let pip_a = 0.45 + 0.50 * (time_sec * 1.1).sin().abs();
            push_rect(rects, (clock_x - 4.0 * u) * scale, (hy - 3.0 * u) * scale, 8.0 * u * scale, 8.0 * u * scale, 4.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, pip_a), accent);

            // Calm frosted bottom auth card + 3 signature Nordic status chips
            let cw = field_w + 88.0 * u;
            let ch = 196.0 * u;
            let cx = field_cx - cw * 0.5;
            let cy = user_y - 44.0 * u;
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 16.0 * u * scale, (1.2 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            for (dx, w_chip, col) in [(-46.0 * u, 28.0 * u, secondary), (-12.0 * u, 44.0 * u, accent), (38.0 * u, 16.0 * u, secondary)] {
                push_rect(rects, (field_cx + dx) * scale, (cy + 13.0 * u) * scale, w_chip * scale, (4.0 * u * scale).max(2.0), 2.5 * scale, 0.0, KIND_RECT, 0.0, with_alpha(col, 0.78), col);
            }
            push_badge(specs, field_cx, cy - 18.0 * u, Align::Center);
        }

        "cyber-hud" => {
            let br_pulse = 0.65 + 0.35 * (time_sec * 2.2).sin().abs() + typing_energy * 0.25;
            push_corner_brackets(rects, lw, lh, 28.0 * u, 32.0 * u, 2.5 * u, scale, with_alpha(accent, br_pulse.min(1.0)));
            // Top-right Night-City cyber telemetry bars
            for i in 0..3 {
                let fi = i as f32;
                let bw = (42.0 + 68.0 * (0.5 + 0.5 * (time_sec * (1.8 + fi * 0.6) + fi * 1.4).sin())) * u;
                push_rect(rects, (lw - 56.0 * u - bw) * scale, (58.0 * u + fi * 12.0 * u) * scale, bw * scale, (4.0 * u * scale).max(2.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(if i == 1 { secondary } else { accent }, 0.72), accent);
            }
            // Vertical glowing spine beside clock + traveling neon pulse bead
            let spine_x = (clock_x - 22.0 * u).max(20.0 * u);
            let spine_top = clock_y - 78.0 * u;
            let spine_h = 198.0 * u;
            push_rect(rects, spine_x * scale, spine_top * scale, 4.0 * u * scale, spine_h * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.65), accent);
            let bead_y = spine_top + (time_sec * 0.45).fract() * (spine_h - 34.0 * u);
            push_rect(rects, (spine_x - 1.5 * u) * scale, bead_y * scale, 7.0 * u * scale, 34.0 * u * scale, 2.0 * scale, 0.0, KIND_RECT, 0.0, secondary, secondary);
            push_badge(specs, clock_x, clock_y - 84.0 * u, Align::Left);

            // Chamfered cut-corner HUD auth deck
            let pad_x = 34.0 * u;
            let cw = field_w + pad_x * 2.0;
            let ch = 224.0 * u;
            let cx = user_x - pad_x;
            let cy = user_y - 42.0 * u;
            push_rect(rects, (cx - 40.0 * u) * scale, (cy - 40.0 * u) * scale, (cw + 80.0 * u) * scale, (ch + 80.0 * u) * scale, 0.0, 0.0, KIND_GLOW, 1.0, glow_col, glow_col);
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 22.0 * u * scale, (2.0 * u * scale).max(1.5), KIND_CHAMFER, 0.0, card_bg, card_border);
            push_rect(rects, cx * scale, (cy + 26.0 * u) * scale, 4.0 * u * scale, (ch - 52.0 * u) * scale, 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
        }

        "velvet-card" => {
            // Wide bottom-anchored plush rounded split-pill capsule (clock left, vertical pearl seam, auth right) + open bokeh sky
            let cw = (lw * 0.76).clamp(760.0 * u, 1140.0 * u);
            let ch = 228.0 * u;
            let cx = (lw - cw) * 0.5;
            let cy = lh * 0.76 - ch * 0.5;
            // Warm floating pastel bokeh orbs across open upper sky
            for (bx, by, br, ph) in [
                (lw * 0.16, lh * 0.22, 64.0 * u, 0.0_f32),
                (lw * 0.42, lh * 0.16, 46.0 * u, 1.4),
                (lw * 0.78, lh * 0.26, 76.0 * u, 2.7),
                (lw * 0.62, lh * 0.42, 38.0 * u, 4.1),
            ] {
                let drift = (time_sec * 0.6 + ph).sin() * 8.0 * u;
                push_rect(rects, (bx - br) * scale, (by + drift - br) * scale, br * 2.0 * scale, br * 2.0 * scale, 0.0, 0.0, KIND_GLOW, 1.0, with_alpha(accent, 0.22), accent);
            }
            push_rect(rects, (cx - 50.0 * u) * scale, (cy - 40.0 * u) * scale, (cw + 100.0 * u) * scale, (ch + 80.0 * u) * scale, 0.0, 0.0, KIND_GLOW, 1.0, glow_col, glow_col);
            // Plush 44px velvet split-pill canopy
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 44.0 * u * scale, (1.5 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            // Floating top 3-pearl pill crest centered over the split seam
            let crest_w = 136.0 * u;
            let crest_h = 26.0 * u;
            let seam_x = lw * 0.48;
            push_rect(rects, (seam_x - crest_w * 0.5) * scale, (cy - crest_h * 0.5) * scale, crest_w * scale, crest_h * scale, (crest_h * 0.5) * scale, (1.2 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            for (idx, dx) in [-26.0 * u, 0.0, 26.0 * u].iter().enumerate() {
                let pa = 0.55 + 0.45 * (time_sec * 1.5 + idx as f32 * 1.2).sin().abs();
                let pc = if idx == 1 { secondary } else { accent };
                push_rect(rects, (seam_x + dx - 4.0 * u) * scale, (cy - 4.0 * u) * scale, 8.0 * u * scale, 8.0 * u * scale, 4.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(pc, pa), pc);
            }
            // Soft vertical velvet seam dividing clock compartment (left) and auth compartment (right)
            push_rect(rects, (seam_x - 0.5 * u) * scale, (cy + 34.0 * u) * scale, (1.2 * u * scale).max(1.0), (ch - 68.0 * u) * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.42), accent);
            push_badge(specs, seam_x, cy - 30.0 * u, Align::Center);
        }

        "zen-split" => {
            let seam_x = lw * 0.50;
            let seam_h = 340.0 * u;
            let seam_top = lh * 0.50 - seam_h * 0.5;
            // Slow expanding zen water ripple behind the shoji divider
            let rp = (time_sec * 0.16).fract();
            let rd = (80.0 + rp * 420.0) * u;
            let ra = (1.0 - rp).powi(2) * 0.34;
            if ra > 0.01 {
                push_rect(rects, (seam_x - rd * 0.5) * scale, (lh * 0.50 - rd * 0.5) * scale, rd * scale, rd * scale, 0.0, (1.2 * u * scale).max(1.0), KIND_RING, 0.0, accent, with_alpha(accent, ra));
            }
            // Subtle translucent shoji band behind the split + top/bottom horizontal lattice rails
            let band_w = (900.0 * u).min(lw * 0.86);
            push_rect(rects, (seam_x - band_w * 0.5) * scale, (seam_top - 22.0 * u) * scale, band_w * scale, (seam_h + 44.0 * u) * scale, 6.0 * u * scale, (1.0 * u * scale).max(1.0), KIND_ENGRAVED, 8.0 * u * scale, with_alpha(card_bg, 0.85), with_alpha(card_border, 0.55));
            push_rect(rects, (seam_x - band_w * 0.44) * scale, (seam_top + 10.0 * u) * scale, (band_w * 0.88) * scale, (1.0 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.24), accent);
            push_rect(rects, (seam_x - band_w * 0.44) * scale, (seam_top + seam_h - 10.0 * u) * scale, (band_w * 0.88) * scale, (1.0 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.24), accent);
            // Vertical shoji seam
            push_rect(rects, seam_x * scale, seam_top * scale, (1.5 * u * scale).max(1.0), seam_h * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.55), accent);
            // Breathing hanko stamp accent square above the seam
            let stamp = (14.0 + (time_sec * 1.4).sin() * 1.2) * u;
            push_rect(rects, (seam_x - stamp * 0.5) * scale, (seam_top - 6.0 * u) * scale, stamp * scale, stamp * scale, 2.0 * scale, 0.0, KIND_RECT, 0.0, accent, accent);
            push_badge(specs, clock_x, clock_y - 84.0 * u, Align::Right);
        }

        "everforest-sanctuary" => {
            let pad_x = 46.0 * u;
            let cw = field_w + pad_x * 2.0;
            let top = clock_y - 98.0 * u;
            let bot = field_cy + field_h * 0.5 + 88.0 * u;
            let ch = bot - top;
            let cx = user_x - pad_x;
            push_rect(rects, cx * scale, top * scale, cw * scale, ch * scale, 18.0 * u * scale, (1.4 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            // Vertical botanical stem accent along left interior + 3 softly pulsing dew pearls
            push_rect(rects, (cx + 14.0 * u) * scale, (top + 28.0 * u) * scale, (3.0 * u * scale).max(2.0), (ch - 56.0 * u) * scale, 2.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.72), accent);
            for idx in 0..3 {
                let da = 0.45 + 0.50 * (time_sec * 1.3 + idx as f32 * 0.9).sin().abs();
                let dc = if idx == 1 { secondary } else { accent };
                push_rect(rects, (cx + 26.0 * u + idx as f32 * 13.0 * u) * scale, (top + 26.0 * u) * scale, 7.0 * u * scale, 7.0 * u * scale, 4.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(dc, da), dc);
            }
            let div_y = (date_y + user_y) * 0.5;
            push_rect(rects, user_x * scale, div_y * scale, field_w * scale, (1.0 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.34), accent);
            push_badge(specs, user_x + 30.0 * u, top + 29.0 * u, Align::Left);
        }

        "crimson-eclipse" => {
            let r_cy = clock_y + 12.0 * u;
            let ring_d = 350.0 * u;
            push_rect(rects, (clock_x - ring_d * 0.72) * scale, (r_cy - ring_d * 0.72) * scale, (ring_d * 1.44) * scale, (ring_d * 1.44) * scale, 0.0, 0.0, KIND_GLOW, 1.0, glow_col, glow_col);
            // Horizontal solar corona wings extending from eclipse equator (Corona HUD DNA)
            let wing_w = 148.0 * u;
            push_rect(rects, (clock_x - ring_d * 0.56 - wing_w) * scale, r_cy * scale, wing_w * scale, (2.0 * u * scale).max(1.2), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.55), accent);
            push_rect(rects, (clock_x + ring_d * 0.56) * scale, r_cy * scale, wing_w * scale, (2.0 * u * scale).max(1.2), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.55), accent);
            push_rect(rects, (clock_x - ring_d * 0.5) * scale, (r_cy - ring_d * 0.5) * scale, ring_d * scale, ring_d * scale, 0.0, (2.4 * u * scale).max(1.5), KIND_RING, 0.0, accent, with_alpha(accent, 0.60));
            // Rotating solar corona flare traveling smoothly around the eclipse rim
            push_rect(rects, (clock_x - ring_d * 0.5) * scale, (r_cy - ring_d * 0.5) * scale, ring_d * scale, ring_d * scale, 0.0, (4.5 * u * scale).max(2.5), KIND_ECLIPSE_ARC, 0.0, secondary, with_alpha(secondary, 0.95));
            push_rect(rects, (clock_x - ring_d * 0.56) * scale, (r_cy - ring_d * 0.56) * scale, (ring_d * 1.12) * scale, (ring_d * 1.12) * scale, 0.0, (1.2 * u * scale).max(1.0), KIND_RING, -18.0, accent, with_alpha(accent, 0.36));

            // Auth bay with bold crimson top & bottom stripes
            let cw = field_w + 96.0 * u;
            let ch = 198.0 * u;
            let cx = field_cx - cw * 0.5;
            let cy = user_y - 38.0 * u;
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 6.0 * u * scale, (1.6 * u * scale).max(1.0), KIND_STRIPE, -(3.5 * u * scale), card_bg, card_border);
            push_rect(rects, cx * scale, (cy + ch - 2.5 * u) * scale, cw * scale, (2.5 * u * scale).max(1.5), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.75), accent);
            push_badge(specs, field_cx, cy + 16.0 * u, Align::Center);
        }

        "aurora-dual" => {
            // Full-width Soundstage TOP header ribbon (clock left + 16-bar live dancing EQ right!)
            let rib_h = 196.0 * u;
            push_rect(rects, 0.0, 0.0, lw * scale, rib_h * scale, 0.0, 0.0, KIND_GLASS, 0.0, card_bg, card_border);
            push_rect(rects, 0.0, rib_h * scale, lw * scale, (2.2 * u * scale).max(1.2), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.78), accent);
            push_badge(specs, lw * 0.93, 38.0 * u, Align::Right);
            let eq_base = rib_h - 26.0 * u;
            for i in 0..16 {
                let fi = i as f32;
                let h_eq = (14.0 + ((time_sec * (2.4 + fi * 0.28) + fi * 0.85).sin().abs()) * (72.0 + typing_energy * 36.0)) * u;
                let ex = lw * 0.93 - (15.0 - fi) * 22.0 * u;
                let ecol = if i % 2 == 0 { accent } else { secondary };
                push_rect(rects, (ex - 5.0 * u) * scale, (eq_base - h_eq) * scale, 10.0 * u * scale, h_eq * scale, 5.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(ecol, 0.82), ecol);
            }

            // Bottom floating luminous glass pill capsule
            let bot_w = field_w + 104.0 * u;
            let bot_h = 176.0 * u;
            let bot_x = field_cx - bot_w * 0.5;
            let bot_y = user_y - 36.0 * u;
            push_rect(rects, (bot_x - 50.0 * u) * scale, (bot_y - 30.0 * u) * scale, (bot_w + 100.0 * u) * scale, (bot_h + 60.0 * u) * scale, 0.0, 0.0, KIND_GLOW, 1.0, with_alpha(secondary, 0.28), secondary);
            push_rect(rects, bot_x * scale, bot_y * scale, bot_w * scale, bot_h * scale, 28.0 * u * scale, (1.4 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
        }

        "sakura-corner" => {
            // Top-center floating sakura notch pill (Tokyo Sakura Top-Notch bar DNA)
            let nw = 196.0 * u;
            let nh = 26.0 * u;
            push_rect(rects, (lw * 0.50 - nw * 0.5) * scale, 0.0, nw * scale, nh * scale, 13.0 * u * scale, (1.2 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            let blossom_a = 0.50 + 0.50 * (time_sec * 1.6).sin().abs();
            push_rect(rects, (lw * 0.50 - 22.0 * u) * scale, (nh * 0.5 - 2.0 * u) * scale, 44.0 * u * scale, 4.0 * u * scale, 2.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, blossom_a), accent);

            // Floating bottom-left cherry-blossom glass pod
            let cw = field_w + 86.0 * u;
            let ch = 210.0 * u;
            let cx = field_cx - cw * 0.5;
            let cy = user_y - 46.0 * u;
            push_rect(rects, (cx - 48.0 * u) * scale, (cy - 48.0 * u) * scale, (cw + 96.0 * u) * scale, (ch + 96.0 * u) * scale, 0.0, 0.0, KIND_GLOW, 0.0, glow_col, glow_col);
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 22.0 * u * scale, (1.4 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            push_badge(specs, field_cx, cy + 20.0 * u, Align::Center);
            // Soft accent hairline beneath top-right clock/date
            push_rect(rects, (clock_x - 160.0 * u) * scale, (date_y + 22.0 * u) * scale, 160.0 * u * scale, (2.0 * u * scale).max(1.0), 2.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.72), accent);
        }

        "frost-glass" => {
            // Full-width horizontal frosted glass ribbon band across screen middle (clock left, prism seam, auth right)
            let band_top = lh * 0.34;
            let band_h = lh * 0.32;
            push_rect(rects, 0.0, (band_top - 10.0 * u) * scale, lw * scale, (band_h + 20.0 * u) * scale, 0.0, 0.0, KIND_GLASS, 0.0, with_alpha(card_bg, 0.26), with_alpha(card_border, 0.36));
            push_rect(rects, 0.0, band_top * scale, lw * scale, band_h * scale, 0.0, 0.0, KIND_GLASS, 0.0, card_bg, card_border);
            push_rect(rects, 0.0, band_top * scale, lw * scale, (1.8 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(card_border, 0.75), card_border);
            push_rect(rects, 0.0, (band_top + band_h) * scale, lw * scale, (1.8 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(card_border, 0.75), card_border);
            // Center crystalline vertical prism divider + gleaming specular nodes
            let mid_x = lw * 0.49;
            push_rect(rects, mid_x * scale, (band_top + 28.0 * u) * scale, (1.6 * u * scale).max(1.0), (band_h - 56.0 * u) * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.70), accent);
            for (idx, (px, py)) in [(mid_x, band_top), (mid_x, band_top + band_h), (lw * 0.12, band_top), (lw * 0.88, band_top + band_h)].iter().enumerate() {
                let gl = 0.45 + 0.55 * (time_sec * 1.4 + idx as f32 * 1.57).sin().abs();
                push_rect(rects, (px - 4.0 * u) * scale, (py - 4.0 * u) * scale, 8.0 * u * scale, 8.0 * u * scale, 4.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, gl), accent);
            }
            push_badge(specs, lw * 0.49, band_top - 20.0 * u, Align::Center);
        }

        "rog-deck" => {
            // Full-width ROG Armory telemetry TOP header bar + heavy chamfered cockpit in BOTTOM-RIGHT
            let bar_h = 152.0 * u;
            push_rect(rects, 0.0, 0.0, lw * scale, bar_h * scale, 0.0, 0.0, KIND_RECT, 0.0, card_bg, card_bg);
            push_rect(rects, 0.0, bar_h * scale, lw * scale, (3.2 * u * scale).max(2.0), 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            push_badge(specs, lw * 0.94, 34.0 * u, Align::Right);
            // Animated ROG Armory bars inside top-right header
            for i in 0..4 {
                let fi = i as f32;
                let fill_w = (64.0 + 180.0 * (0.45 + 0.55 * (time_sec * (2.2 + fi * 0.5) + fi).sin().abs())) * u;
                push_rect(rects, (lw * 0.94 - fill_w) * scale, (56.0 * u + fi * 18.0 * u) * scale, fill_w * scale, (8.0 * u * scale).max(3.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(if i % 2 == 0 { accent } else { secondary }, 0.88), accent);
            }

            // Heavy BOTTOM-RIGHT chamfered cockpit bay
            let pad_x = 38.0 * u;
            let cw = field_w + pad_x * 2.0;
            let ch = 228.0 * u;
            let cx = field_cx - cw * 0.5;
            let cy = user_y - 46.0 * u;
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 24.0 * u * scale, (2.2 * u * scale).max(1.5), KIND_CHAMFER, 0.0, card_bg, card_border);
            push_rect(rects, (cx + 28.0 * u) * scale, cy * scale, (cw - 56.0 * u) * scale, (4.0 * u * scale).max(2.0), 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            push_rect(rects, (cx + 28.0 * u) * scale, (cy + ch - 4.0 * u) * scale, (cw - 56.0 * u) * scale, (4.0 * u * scale).max(2.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.72), accent);
        }

        "swiss-sidebar" => {
            // Iconic full-height Swiss editorial left column (open right stage)
            let side_w = (lw * 0.37).max(user_x + field_w + 56.0 * u).min(lw * 0.52);
            push_rect(rects, 0.0, 0.0, side_w * scale, lh * scale, 0.0, 0.0, KIND_RECT, 0.0, card_bg, card_bg);
            // Bold 5px top Matugen accent bar across the sidebar
            push_rect(rects, 0.0, 0.0, side_w * scale, (5.0 * u * scale).max(3.0), 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            // Crisp 1px vertical separator on right edge of sidebar
            push_rect(rects, side_w * scale, 0.0, (1.5 * u * scale).max(1.0), lh * scale, 0.0, 0.0, KIND_RECT, 0.0, card_border, card_border);
            // Horizontal editorial rule + kinetic Bauhaus registration slider gliding calmly across it
            let rule_y = (date_y + user_y) * 0.5;
            let rule_w = (side_w - clock_x * 2.0).max(120.0 * u);
            push_rect(rects, clock_x * scale, rule_y * scale, rule_w * scale, (2.0 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.45), accent);
            let tick_w = 54.0 * u;
            let tick_x = clock_x + (0.5 + 0.5 * (time_sec * 0.65).sin()) * (rule_w - tick_w);
            push_rect(rects, tick_x * scale, (rule_y - 1.5 * u) * scale, tick_w * scale, (5.0 * u * scale).max(3.0), 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            // Rhythmic Bauhaus pulse square on right edge of sidebar top
            let pulse_a = 0.35 + 0.65 * (time_sec * std::f32::consts::PI).sin().abs();
            push_rect(rects, (side_w - 36.0 * u) * scale, 50.0 * u * scale, 10.0 * u * scale, 10.0 * u * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, pulse_a), accent);
            push_badge(specs, clock_x, 56.0 * u, Align::Left);
        }

        "retro-tty" => {
            let cw = 600.0 * u;
            let bar_h = 34.0 * u;
            let top = clock_y - 116.0 * u;
            let bot = field_cy + field_h * 0.5 + 90.0 * u;
            let ch = bot - top;
            let cx = field_cx - cw * 0.5;
            push_rect(rects, (cx - 48.0 * u) * scale, (top - 48.0 * u) * scale, (cw + 96.0 * u) * scale, (ch + 96.0 * u) * scale, 0.0, 0.0, KIND_GLOW, 0.0, glow_col, glow_col);
            push_rect(rects, cx * scale, top * scale, cw * scale, ch * scale, 0.0, (2.0 * u * scale).max(1.5), KIND_TECH, 0.0, card_bg, card_border);
            // Terminal titlebar strip + blinking CRT phosphor block cursor LED
            push_rect(rects, cx * scale, top * scale, cw * scale, bar_h * scale, 0.0, (1.5 * u * scale).max(1.0), KIND_RECT, 0.0, with_alpha(accent, 0.18), card_border);
            let blink = if ((time_sec * 2.0) as i32) % 2 == 0 { 0.92 } else { 0.18 };
            push_rect(rects, (cx + cw - 24.0 * u) * scale, (top + 10.0 * u) * scale, 10.0 * u * scale, 14.0 * u * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, blink), accent);
            push_badge(specs, field_cx, top + bar_h * 0.5, Align::Center);
        }

        "archipelago-islands" => {
            let bob1 = (time_sec * 0.72).sin() * 7.0 * u;
            let bob2 = (time_sec * 0.64 + 2.1).cos() * 7.0 * u;
            let bob3 = (time_sec * 0.86 + 0.9).sin() * 6.0 * u;
            // Island 1: gently levitating top-left time island
            let iw1 = 380.0 * u;
            let ih1 = 196.0 * u;
            let ix1 = clock_x - iw1 * 0.5;
            let iy1 = clock_y - 76.0 * u + bob1;
            push_rect(rects, ix1 * scale, iy1 * scale, iw1 * scale, ih1 * scale, 24.0 * u * scale, (1.5 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            push_badge(specs, clock_x, iy1 + 20.0 * u, Align::Center);

            // Island 2 (Trio de Ilhas DNA): miniature levitating status islet top-right
            let iw3 = 144.0 * u;
            let ih3 = 44.0 * u;
            let ix3 = lw * 0.76 - iw3 * 0.5;
            let iy3 = clock_y - 36.0 * u + bob3;
            push_rect(rects, ix3 * scale, iy3 * scale, iw3 * scale, ih3 * scale, 22.0 * u * scale, (1.4 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            for i in 0..3 {
                let da = 0.45 + 0.50 * (time_sec * 1.4 + i as f32 * 1.1).sin().abs();
                let dc = if i == 1 { secondary } else { accent };
                push_rect(rects, (ix3 + 38.0 * u + i as f32 * 28.0 * u) * scale, (iy3 + 17.0 * u) * scale, 10.0 * u * scale, 10.0 * u * scale, 5.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(dc, da), dc);
            }

            // Island 3: gently levitating bottom-right auth island
            let iw2 = field_w + 84.0 * u;
            let ih2 = 204.0 * u;
            let ix2 = field_cx - iw2 * 0.5;
            let iy2 = user_y - 42.0 * u + bob2;
            push_rect(rects, (ix2 - 44.0 * u) * scale, (iy2 - 44.0 * u) * scale, (iw2 + 88.0 * u) * scale, (ih2 + 88.0 * u) * scale, 0.0, 0.0, KIND_GLOW, 1.0, glow_col, glow_col);
            push_rect(rects, ix2 * scale, iy2 * scale, iw2 * scale, ih2 * scale, 24.0 * u * scale, (1.5 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
        }

        "macos-dock" => {
            // Subtle top-center macOS Dynamic Island status pill
            let pill_w = 152.0 * u;
            let pill_h = 26.0 * u;
            push_rect(rects, (lw * 0.50 - pill_w * 0.5) * scale, 18.0 * u * scale, pill_w * scale, pill_h * scale, (pill_h * 0.5) * scale, (1.0 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            let p_a = 0.50 + 0.45 * (time_sec * 1.4).sin().abs();
            push_rect(rects, (lw * 0.50 - 30.0 * u) * scale, 28.0 * u * scale, 60.0 * u * scale, 6.0 * u * scale, 3.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, p_a), accent);

            // Compact floating bottom translucent dock capsule + 3 miniature dock indicator pips
            let cw = field_w + 92.0 * u;
            let ch = 164.0 * u;
            let cx = field_cx - cw * 0.5;
            let cy = user_y - 34.0 * u;
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 28.0 * u * scale, (1.2 * u * scale).max(1.0), KIND_GLASS, 0.0, card_bg, card_border);
            for (idx, dx) in [-18.0 * u, 0.0, 18.0 * u].iter().enumerate() {
                let col = if idx == 1 { accent } else { secondary };
                push_rect(rects, (field_cx + dx - 3.0 * u) * scale, (cy + ch - 16.0 * u) * scale, 6.0 * u * scale, 6.0 * u * scale, 3.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(col, 0.72), col);
            }
        }

        "stealth-strip" => {
            // Monolithic full-width bottom bar + live gliding tactical laser horizon pulse
            let strip_top = lh * 0.765;
            let strip_h = lh - strip_top;
            push_rect(rects, 0.0, strip_top * scale, lw * scale, strip_h * scale, 0.0, 0.0, KIND_RECT, 0.0, card_bg, card_bg);
            push_rect(rects, 0.0, strip_top * scale, lw * scale, (1.2 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, card_border, card_border);
            // Traveling laser glint gliding smoothly along the monolith horizon edge
            let laser_w = (220.0 + typing_energy * 140.0) * u;
            let laser_x = (time_sec * 0.24).fract() * (lw + laser_w) - laser_w;
            push_rect(rects, laser_x * scale, (strip_top - 1.0 * u) * scale, laser_w * scale, (3.0 * u * scale).max(2.0), 2.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.85), accent);
            // Subtle tactical status indicator dot breathing next to badge
            let dot_a = 0.35 + 0.65 * (time_sec * 2.2).sin().abs();
            push_rect(rects, (lw * 0.93 + 12.0 * u) * scale, (strip_top + 24.0 * u) * scale, 7.0 * u * scale, 7.0 * u * scale, 4.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, dot_a), accent);
            push_badge(specs, lw * 0.93, strip_top + 28.0 * u, Align::Right);
        }

        "blueprint-cad" => {
            // Technical drafting sheet perimeter frame + animated CAD registration scanner
            let m = 24.0 * u;
            push_rect(rects, m * scale, m * scale, (lw - m * 2.0) * scale, (lh - m * 2.0) * scale, 0.0, (1.5 * u * scale).max(1.0), KIND_RECT, 0.0, [0.0, 0.0, 0.0, 0.0], with_alpha(accent, 0.45));
            push_corner_brackets(rects, lw, lh, m, 24.0 * u, 2.5 * u, scale, with_alpha(accent, 0.85));
            // Animated hairline CAD registration marker gliding along top sheet border
            let scan_x = m + (0.5 + 0.5 * (time_sec * 0.35).sin()) * (lw - m * 2.0 - 80.0 * u);
            push_rect(rects, scan_x * scale, (m - 2.0 * u) * scale, 80.0 * u * scale, (4.0 * u * scale).max(2.0), 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            // Vertical CAD scan hairline sweeping gently across the drawing
            let vx = m + (time_sec * 0.08).fract() * (lw - m * 2.0);
            push_rect(rects, vx * scale, m * scale, (1.0 * u * scale).max(1.0), (lh - m * 2.0) * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.16), accent);

            // Bottom-right CAD title block housing auth + badge
            let pad_x = 32.0 * u;
            let bw = field_w + pad_x * 2.0;
            let bh = 236.0 * u;
            let bx = user_x - pad_x;
            let by = user_y - 54.0 * u;
            push_rect(rects, bx * scale, by * scale, bw * scale, bh * scale, 0.0, (1.8 * u * scale).max(1.2), KIND_TECH, 1.0, card_bg, card_border);
            // Title block top compartment divider
            push_rect(rects, bx * scale, (by + 34.0 * u) * scale, bw * scale, (1.2 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, card_border, card_border);
            push_badge(specs, bx + 18.0 * u, by + 17.0 * u, Align::Left);
        }

        "portal-ring" => {
            // Asymmetric LEFT dimensional vortex + glowing energy conduit + RIGHT lab console
            let r_cy = clock_y + 20.0 * u;
            let d1 = 380.0 * u;
            let d2 = 446.0 * u;
            push_rect(rects, (clock_x - d2 * 0.72) * scale, (r_cy - d2 * 0.72) * scale, (d2 * 1.44) * scale, (d2 * 1.44) * scale, 0.0, 0.0, KIND_GLOW, 1.0, glow_col, glow_col);
            push_rect(rects, (clock_x - d1 * 0.5) * scale, (r_cy - d1 * 0.5) * scale, d1 * scale, d1 * scale, 0.0, (2.8 * u * scale).max(1.5), KIND_RING, 12.0, accent, with_alpha(accent, 0.88));
            push_rect(rects, (clock_x - d2 * 0.5) * scale, (r_cy - d2 * 0.5) * scale, d2 * scale, d2 * scale, 0.0, (1.6 * u * scale).max(1.0), KIND_RING, -24.0, secondary, with_alpha(secondary, 0.60));
            for (spd, phase, col) in [(0.95_f32, 0.0_f32, accent), (-0.72_f32, 2.6_f32, secondary)] {
                let ang = time_sec * spd + phase;
                let sx = clock_x + ang.cos() * (d2 * 0.5);
                let sy = r_cy + ang.sin() * (d2 * 0.5);
                let sd = 11.0 * u;
                push_rect(rects, (sx - sd * 1.6) * scale, (sy - sd * 1.6) * scale, (sd * 3.2) * scale, (sd * 3.2) * scale, 0.0, 0.0, KIND_GLOW, 0.0, with_alpha(col, 0.84), col);
                push_rect(rects, (sx - sd * 0.5) * scale, (sy - sd * 0.5) * scale, sd * scale, sd * scale, (sd * 0.5) * scale, 0.0, KIND_RECT, 0.0, col, col);
            }
            // Horizontal energy conduit linking left portal to right lab console
            let cw = field_w + 88.0 * u;
            let ch = 224.0 * u;
            let cx = field_cx - cw * 0.5;
            let cy = user_y - 50.0 * u;
            let beam_x0 = clock_x + d2 * 0.5;
            let beam_w = (cx - beam_x0).max(20.0 * u);
            push_rect(rects, beam_x0 * scale, (r_cy - 2.0 * u) * scale, beam_w * scale, (4.0 * u * scale).max(2.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.72), accent);
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 18.0 * u * scale, (2.0 * u * scale).max(1.2), KIND_TECH, 1.0, card_bg, card_border);
            push_badge(specs, field_cx, cy + 20.0 * u, Align::Center);
        }

        "baphomet-altar" => {
            // Full-height top-to-bottom ceremonial central obelisk pillar + huge occult seal ring behind it
            let cw = field_w + 132.0 * u;
            let cx = field_cx - cw * 0.5;
            let seal_d = (lh * 0.80).min(lw * 0.62);
            push_rect(rects, (field_cx - seal_d * 0.5) * scale, (lh * 0.5 - seal_d * 0.5) * scale, seal_d * scale, seal_d * scale, 0.0, (2.0 * u * scale).max(1.2), KIND_RING, -15.0, accent, with_alpha(accent, 0.44));
            push_rect(rects, (field_cx - seal_d * 0.36) * scale, (lh * 0.5 - seal_d * 0.36) * scale, (seal_d * 0.72) * scale, (seal_d * 0.72) * scale, 0.0, (1.2 * u * scale).max(1.0), KIND_RING, 24.0, secondary, with_alpha(secondary, 0.30));
            // Full-height monumental pillar touching top & bottom edges
            push_rect(rects, cx * scale, 0.0, cw * scale, lh * scale, 0.0, (2.4 * u * scale).max(1.5), KIND_ENGRAVED, 10.0 * u * scale, card_bg, card_border);
            // Twin ceremonial side rails
            push_rect(rects, (cx - 10.0 * u) * scale, 0.0, (3.0 * u * scale).max(2.0), lh * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.72), accent);
            push_rect(rects, (cx + cw + 7.0 * u) * scale, 0.0, (3.0 * u * scale).max(2.0), lh * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.72), accent);
            push_rect(rects, (field_cx - 120.0 * u) * scale, (lh * 0.50) * scale, 240.0 * u * scale, (1.8 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.70), accent);
            push_badge(specs, field_cx, 48.0 * u, Align::Center);
        }

        "chronos-astrolabe" => {
            // Giant RIGHT triple-ring brass astrolabe dial + LEFT engraved horological auth column
            let r_cy = clock_y + 18.0 * u;
            let d1 = 360.0 * u;
            let d2 = 440.0 * u;
            let d3 = 500.0 * u;
            push_rect(rects, (clock_x - d3 * 0.65) * scale, (r_cy - d3 * 0.65) * scale, (d3 * 1.30) * scale, (d3 * 1.30) * scale, 0.0, 0.0, KIND_GLOW, 1.0, glow_col, glow_col);
            push_rect(rects, (clock_x - d1 * 0.5) * scale, (r_cy - d1 * 0.5) * scale, d1 * scale, d1 * scale, 0.0, (1.6 * u * scale).max(1.0), KIND_RING, -12.0, accent, with_alpha(accent, 0.66));
            push_rect(rects, (clock_x - d2 * 0.5) * scale, (r_cy - d2 * 0.5) * scale, d2 * scale, d2 * scale, 0.0, (2.2 * u * scale).max(1.4), KIND_RING, 36.0, accent, with_alpha(accent, 0.62));
            push_rect(rects, (clock_x - d3 * 0.5) * scale, (r_cy - d3 * 0.5) * scale, d3 * scale, d3 * scale, 0.0, (1.1 * u * scale).max(1.0), KIND_RING, 0.0, secondary, with_alpha(secondary, 0.40));
            let orb_ang = time_sec * 0.45;
            let orb_r = d3 * 0.5;
            let ox = clock_x + orb_ang.cos() * orb_r;
            let oy = r_cy + orb_ang.sin() * orb_r;
            let od = 12.0 * u;
            push_rect(rects, (ox - od * 1.6) * scale, (oy - od * 1.6) * scale, (od * 3.2) * scale, (od * 3.2) * scale, 0.0, 0.0, KIND_GLOW, 0.0, with_alpha(accent, 0.76), accent);
            push_rect(rects, (ox - od * 0.5) * scale, (oy - od * 0.5) * scale, od * scale, od * scale, (od * 0.5) * scale, 0.0, KIND_RECT, 0.0, accent, accent);
            let tick_l = 20.0 * u;
            push_rect(rects, (clock_x - 1.0 * u) * scale, (r_cy - d3 * 0.5 - tick_l * 0.5) * scale, (2.0 * u * scale).max(1.0), tick_l * scale, 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            push_rect(rects, (clock_x - 1.0 * u) * scale, (r_cy + d3 * 0.5 - tick_l * 0.5) * scale, (2.0 * u * scale).max(1.0), tick_l * scale, 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            push_rect(rects, (clock_x - d3 * 0.5 - tick_l * 0.5) * scale, (r_cy - 1.0 * u) * scale, tick_l * scale, (2.0 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            push_rect(rects, (clock_x + d3 * 0.5 - tick_l * 0.5) * scale, (r_cy - 1.0 * u) * scale, tick_l * scale, (2.0 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, accent, accent);

            // Engraved brass vertical auth column on the LEFT
            let cw = field_w + 92.0 * u;
            let ch = 360.0 * u;
            let cx = field_cx - cw * 0.5;
            let cy = lh * 0.50 - ch * 0.5;
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 8.0 * u * scale, (1.8 * u * scale).max(1.2), KIND_ENGRAVED, 7.0 * u * scale, card_bg, card_border);
            push_badge(specs, field_cx, cy + 28.0 * u, Align::Center);
        }

        "sonar-radar" => {
            // UPPER-LEFT tactical PPI radar scope + LOWER-RIGHT sharp military command bay
            let r_cy = clock_y + 18.0 * u;
            let sweep_d = 490.0 * u;
            push_rect(rects, (clock_x - sweep_d * 0.5) * scale, (r_cy - sweep_d * 0.5) * scale, sweep_d * scale, sweep_d * scale, 0.0, 0.0, KIND_RADAR_SWEEP, 0.0, accent, with_alpha(accent, 0.88));
            let ping_phase = (time_sec * 0.28).fract();
            let ping_d = (110.0 + ping_phase * 380.0) * u;
            let ping_a = (1.0 - ping_phase).powi(2) * 0.45;
            if ping_a > 0.01 {
                push_rect(rects, (clock_x - ping_d * 0.5) * scale, (r_cy - ping_d * 0.5) * scale, ping_d * scale, ping_d * scale, 0.0, (1.6 * u * scale).max(1.0), KIND_RING, 0.0, accent, with_alpha(accent, ping_a));
            }
            for (diam, alpha, dashes) in [(240.0 * u, 0.52, 0.0), (365.0 * u, 0.40, -24.0), (490.0 * u, 0.28, 0.0)] {
                push_rect(rects, (clock_x - diam * 0.5) * scale, (r_cy - diam * 0.5) * scale, diam * scale, diam * scale, 0.0, (1.4 * u * scale).max(1.0), KIND_RING, dashes, accent, with_alpha(accent, alpha));
            }
            let axis = 520.0 * u;
            push_rect(rects, (clock_x - axis * 0.5) * scale, r_cy * scale, axis * scale, (1.0 * u * scale).max(1.0), 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.26), accent);
            push_rect(rects, clock_x * scale, (r_cy - axis * 0.5) * scale, (1.0 * u * scale).max(1.0), axis * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.26), accent);

            // LOWER-RIGHT sharp sonar telemetry bay
            let cw = field_w + 96.0 * u;
            let ch = 216.0 * u;
            let cx = field_cx - cw * 0.5;
            let cy = user_y - 48.0 * u;
            push_rect(rects, cx * scale, cy * scale, cw * scale, ch * scale, 0.0, (2.0 * u * scale).max(1.2), KIND_TECH, 1.0, card_bg, card_border);
            push_badge(specs, field_cx, cy + 20.0 * u, Align::Center);
        }

        "origami-fold" => {
            // Full-height RIGHT folded-paper wing (38%) + hard offset shadow + TOP-LEFT giant architectural clock
            let wing_w = (lw * 0.37).max(field_w + 100.0 * u).min(lw * 0.46);
            let wx = lw - wing_w;
            // Hard offset origami paper shadow along the left fold seam
            push_rect(rects, (wx - 14.0 * u) * scale, 0.0, 14.0 * u * scale, lh * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.26), accent);
            // Full-height sharp folded wing on RIGHT edge with bold 6px left fold crease
            push_rect(rects, wx * scale, 0.0, wing_w * scale, lh * scale, 0.0, (2.0 * u * scale).max(1.5), KIND_STRIPE, 6.0 * u * scale, card_bg, card_border);
            push_badge(specs, user_x, 56.0 * u, Align::Left);
            // Architectural accent bar under top-left giant clock + folded bottom-left paper ribbon step
            push_rect(rects, clock_x * scale, (date_y + 22.0 * u) * scale, 220.0 * u * scale, (4.0 * u * scale).max(2.0), 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            let rw = 160.0 * u;
            let rh = 28.0 * u;
            let rx = clock_x;
            let ry = lh - 78.0 * u;
            push_rect(rects, (rx + 6.0 * u) * scale, (ry + 6.0 * u) * scale, rw * scale, rh * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.24), accent);
            push_rect(rects, rx * scale, ry * scale, rw * scale, rh * scale, 0.0, (1.5 * u * scale).max(1.0), KIND_STRIPE, 4.0 * u * scale, card_bg, card_border);
        }

        "tape-cassette" => {
            let deck_w = (790.0 * u).min(lw * 0.88);
            let deck_h = 266.0 * u;
            let dx = lw * 0.50 - deck_w * 0.5;
            let dy = lh * 0.525 - deck_h * 0.5;
            push_rect(rects, (dx - 50.0 * u) * scale, (dy - 40.0 * u) * scale, (deck_w + 100.0 * u) * scale, (deck_h + 80.0 * u) * scale, 0.0, 0.0, KIND_GLOW, 0.0, glow_col, glow_col);
            push_rect(rects, dx * scale, dy * scale, deck_w * scale, deck_h * scale, 8.0 * u * scale, (2.0 * u * scale).max(1.5), KIND_TECH, 0.0, card_bg, card_border);
            // Thick neon cassette top & bottom stripes
            push_rect(rects, dx * scale, dy * scale, deck_w * scale, (4.0 * u * scale).max(2.5), 0.0, 0.0, KIND_RECT, 0.0, accent, accent);
            push_rect(rects, dx * scale, (dy + deck_h - 4.0 * u) * scale, deck_w * scale, (4.0 * u * scale).max(2.5), 0.0, 0.0, KIND_RECT, 0.0, secondary, secondary);
            // Center vertical divider splitting clock deck and auth bay
            push_rect(rects, (lw * 0.50) * scale, (dy + 38.0 * u) * scale, (1.5 * u * scale).max(1.0), (deck_h - 62.0 * u) * scale, 0.0, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.45), accent);
            // Subtle rotating cassette spool rings + reactive stereo VU meter on center divider
            let spool_d = 28.0 * u;
            push_rect(rects, (dx + 16.0 * u) * scale, (dy + deck_h - 40.0 * u) * scale, spool_d * scale, spool_d * scale, 0.0, (1.3 * u * scale).max(1.0), KIND_RING, 6.0, accent, with_alpha(accent, 0.52));
            push_rect(rects, (dx + deck_w - 44.0 * u) * scale, (dy + deck_h - 40.0 * u) * scale, spool_d * scale, spool_d * scale, 0.0, (1.3 * u * scale).max(1.0), KIND_RING, 6.0, secondary, with_alpha(secondary, 0.52));
            let vu_h = (28.0 + ((time_sec * 4.5).sin().abs() * 34.0 + typing_energy * 80.0)).min(deck_h - 80.0 * u) * u;
            push_rect(rects, (lw * 0.50 - 3.0 * u) * scale, (dy + deck_h - 28.0 * u - vu_h) * scale, 6.0 * u * scale, vu_h * scale, 2.0 * scale, 0.0, KIND_RECT, 0.0, with_alpha(accent, 0.78), accent);
            push_badge(specs, lw * 0.50, dy + 22.0 * u, Align::Center);
        }

        "biolum-dome" => {
            // Bottom-anchored abyssal semicircular reef dome rising from the floor + floating upper-ocean clock
            let dome_w = (field_w + 260.0 * u).min(lw * 0.72);
            let dome_h = lh * 0.56;
            let cx = field_cx - dome_w * 0.5;
            let top = lh - dome_h * 0.82;
            let bob1 = (time_sec * 0.65).sin() * 9.0 * u;
            let bob2 = (time_sec * 0.85 + 1.9).cos() * 7.0 * u;
            push_rect(rects, (field_cx - dome_w * 0.72) * scale, (top - 60.0 * u) * scale, (dome_w * 1.44) * scale, (dome_h + 60.0 * u) * scale, 0.0, 0.0, KIND_GLOW, 1.0, glow_col, glow_col);
            // Outer semi-circular submarine reef arch hugging the bottom edge
            push_rect(rects, cx * scale, top * scale, dome_w * scale, dome_h * scale, (dome_w * 0.48) * scale, (2.0 * u * scale).max(1.2), KIND_GLASS, 0.0, card_bg, card_border);
            // Two floating reef bubble rings rising beside the dome shoulders
            push_rect(rects, (cx - 46.0 * u) * scale, (top + 30.0 * u + bob1) * scale, 88.0 * u * scale, 88.0 * u * scale, 0.0, (1.5 * u * scale).max(1.0), KIND_RING, 0.0, secondary, with_alpha(secondary, 0.44));
            push_rect(rects, (cx + dome_w - 30.0 * u) * scale, (top + 56.0 * u + bob2) * scale, 64.0 * u * scale, 64.0 * u * scale, 0.0, (1.5 * u * scale).max(1.0), KIND_RING, 0.0, accent, with_alpha(accent, 0.52));
            push_badge(specs, field_cx, top + 46.0 * u, Align::Center);
        }

        _ => {}
    }
}

fn make_bg_bind(
    device: &wgpu::Device,
    layout: &BindGroupLayout,
    uniform: &wgpu::Buffer,
    texture_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("soberano-lock-bg-bind"),
        layout,
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::TextureView(texture_view),
            },
            BindGroupEntry {
                binding: 2,
                resource: BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn make_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> wgpu::Texture {
    let tex = device.create_texture(&TextureDescriptor {
        label: Some("soberano-lock-bg-texture"),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8UnormSrgb,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: TextureAspect::All,
        },
        rgba,
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    tex
}

fn create_wl_surface(
    instance: &wgpu::Instance,
    display_ptr: NonNull<c_void>,
    wl_surface: &wl_surface::WlSurface,
) -> Result<Surface<'static>, String> {
    let surface_ptr = NonNull::new(wl_surface.id().as_ptr() as *mut c_void)
        .ok_or_else(|| "wl_surface nulo".to_string())?;
    // SAFETY: both the wl_display and the wl_surface outlive the returned wgpu
    // Surface (RenderTarget is dropped before the lock surface / connection).
    unsafe {
        instance
            .create_surface_unsafe(SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(RawDisplayHandle::Wayland(WaylandDisplayHandle::new(
                    display_ptr,
                ))),
                raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(surface_ptr)),
            })
            .map_err(|e| format!("create_surface (Wayland) falhou: {e}"))
    }
}

fn build_target(
    surface: Surface<'static>,
    caps: &wgpu::SurfaceCapabilities,
    format: TextureFormat,
) -> RenderTarget {
    let alpha_mode = caps
        .alpha_modes
        .iter()
        .copied()
        .find(|m| *m == CompositeAlphaMode::Opaque)
        .unwrap_or(caps.alpha_modes[0]);
    let present_mode = if caps.present_modes.contains(&PresentMode::Fifo) {
        PresentMode::Fifo
    } else {
        caps.present_modes[0]
    };
    let config = SurfaceConfiguration {
        usage: TextureUsages::RENDER_ATTACHMENT,
        format,
        color_space: SurfaceColorSpace::Auto,
        width: 1,
        height: 1,
        present_mode,
        desired_maximum_frame_latency: 2,
        alpha_mode,
        view_formats: vec![],
    };
    RenderTarget {
        surface,
        config,
        logical: (1, 1),
        buffer_scale: 1,
        needs_configure: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_dock_fits_all_23_themes_without_overlap_or_overflow() {
        let suites: Vec<Vec<String>> = vec![
            vec![
                "Desktop".to_string(),
                "Big Picture".to_string(),
                "Fortnite · EAC".to_string(),
            ],
            vec![
                "Desktop · soberano".to_string(),
                "Big Picture · soberano".to_string(),
                "Desktop · arch".to_string(),
                "Big Picture · arch".to_string(),
            ],
        ];
        for labels in &suites {
            for (lw, lh) in [(1920.0_f32, 1080.0_f32), (1280.0_f32, 720.0_f32)] {
                let u = (lh / 1080.0).clamp(0.5, 3.0);
                for id in 1..=23u8 {
                    let cfg = presets::preset_for_builtin(id);
                    let style = cfg.layout.style.as_str();
                    let rects = compute_profile_dock(style, &cfg, lw, lh, labels);
                    assert_eq!(rects.len(), labels.len(), "theme {id} ({style})");
                    for (i, r) in rects.iter().enumerate() {
                        assert!(r.x >= 0.0 && r.y >= 0.0, "theme {id} ({style}) pill {i} negative");
                        assert!(
                            r.x + r.w <= lw + 0.5 && r.y + r.h <= lh + 0.5,
                            "theme {id} ({style}) pill {i} overflow: {r:?} on {lw}x{lh}"
                        );
                        // Ensure zero 2D overlap between ANY pair of pills
                        for (j, o) in rects.iter().enumerate() {
                            if j <= i {
                                continue;
                            }
                            let overlap = r.x < o.x + o.w
                                && r.x + r.w > o.x
                                && r.y < o.y + o.h
                                && r.y + r.h > o.y;
                            assert!(
                                !overlap,
                                "theme {id} ({style}) pills {i} ({r:?}) and {j} ({o:?}) overlap"
                            );
                        }
                        // Ensure fitted label mathematically stays inside pill inner width
                        let base_sz = if style == "baphomet-altar" { 11.2 * u } else { 12.4 * u };
                        let (txt, sz) = fit_pill_label(&labels[i].to_uppercase(), r.w, base_sz, u);
                        let est_w = (txt.chars().count() as f32) * sz * 0.68;
                        assert!(
                            est_w <= r.w - 10.0 * u,
                            "theme {id} ({style}) pill {i} text '{txt}' ({est_w:.1}px) overflows pill width {:.1}px",
                            r.w
                        );
                        // Ensure zero collision with the password box
                        let fw = cfg.password.width * u;
                        let fh = cfg.password.height * u;
                        let auth_align = parse_align(&cfg.layout.auth_align);
                        let (_, _, _, _, _, _, fcx, fcy, _, _, _, _, _) =
                            compute_layout_anchors(style, &cfg, lw, lh, u, fw, 0.0, auth_align);
                        let fx0 = fcx - fw * 0.5;
                        let fx1 = fcx + fw * 0.5;
                        let fy0 = fcy - fh * 0.5;
                        let fy1 = fcy + fh * 0.5;
                        let overlaps_pw = r.x < fx1 && r.x + r.w > fx0 && r.y < fy1 && r.y + r.h > fy0;
                        assert!(
                            !overlaps_pw,
                            "theme {id} ({style}) pill {i} ({r:?}) collides with password field ({fx0},{fy0})..({fx1},{fy1})"
                        );
                    }
                }
            }
        }
    }
}
