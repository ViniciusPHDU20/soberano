//! wgpu renderer: wallpaper/background shader, rounded-rectangle SDF shader
//! and glyphon text. One device/queue is shared across every locked output.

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

const MAX_RECTS: usize = 32;
const RECT_STRIDE: usize = 64; // 16 floats

pub enum UiTone {
    Accent,
    Error,
    Warning,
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
    /// Horizontal shake offset in reference px (1080p logical space).
    pub shake_ref_px: f32,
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
}

const BG_WGSL: &str = r#"
struct BgU {
    cover: vec4<f32>,
    params: vec4<f32>,
    overlay: vec4<f32>,
    canvas: vec4<f32>,
    viewport: vec4<f32>,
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

fn sample_bg(uv: vec2<f32>) -> vec3<f32> {
    let centered = uv - vec2<f32>(0.5, 0.5);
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
            var acc = vec3<f32>(0.0);
            var wsum = 0.0;
            for (var i = -2; i <= 2; i = i + 1) {
                for (var j = -2; j <= 2; j = j + 1) {
                    let fi = f32(i);
                    let fj = f32(j);
                    let o = vec2<f32>(fi, fj) * (r * 0.5);
                    let w = exp(-(fi * fi + fj * fj) * 0.35);
                    acc = acc + sample_bg(in.uv + o * u.viewport.zw) * w;
                    wsum = wsum + w;
                }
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
    return vec4<f32>(rgb, 1.0);
}
"#;

const RECT_WGSL: &str = r#"
struct RectU {
    viewport: vec4<f32>,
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

@fragment
fn fs_rect(in: VOut) -> @location(0) vec4<f32> {
    let size = in.size;
    let r = min(in.params.x, min(size.x, size.y) * 0.5);
    let bw = in.params.y;
    let p = in.local - size * 0.5;
    let q = abs(p) - (size * 0.5 - vec2<f32>(r, r));
    let d = length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
    let aa = 0.75;
    let coverage = 1.0 - smoothstep(-aa, aa, d);
    var col = in.fill;
    if (bw > 0.0) {
        let border_mix = smoothstep(-bw - 0.5, -bw + 0.5, d);
        col = mix(in.fill, in.border, border_mix);
    }
    return vec4<f32>(col.rgb, col.a * coverage);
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
                visibility: ShaderStages::VERTEX,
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
        let font_system = FontSystem::new();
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
        };
        self.queue
            .write_buffer(&self.bg_uniform, 0, bytemuck::bytes_of(&bg_uniform));
        let rect_uniform = RectUniform { viewport: [pw, ph, 0.0, 0.0] };
        self.queue
            .write_buffer(&self.rect_uniform, 0, bytemuck::bytes_of(&rect_uniform));

        let shake = ui.shake_ref_px * u;
        let mut rects: Vec<RectInstance> = Vec::with_capacity(4);

        // ---- password field ----
        let pcfg = &cfg.password;
        let field_cx = pcfg.x * logical_w + shake;
        let field_cy = pcfg.y * logical_h;
        let field_w = pcfg.width * u;
        let field_h = pcfg.height * u;
        let field_radius = if pcfg.radius >= 999.0 {
            field_h * 0.5
        } else {
            pcfg.radius * u
        };
        let border_color = match &ui.status {
            Some((_, UiTone::Error)) => pal.error,
            Some((_, UiTone::Accent)) => pal.field_border_focus,
            _ if !ui.input_placeholder => pal.field_border_focus,
            _ => pal.field_border,
        };
        rects.push(rect_instance(
            (field_cx - field_w * 0.5) * scale,
            (field_cy - field_h * 0.5) * scale,
            field_w * scale,
            field_h * scale,
            field_radius * scale,
            (pcfg.border_width * u * scale).max(1.0),
            pal.field_bg.to_linear(),
            border_color.to_linear(),
        ));

        // ---- caps lock pill ----
        let caps_text = "Caps Lock ativado";
        let caps_size = 13.0 * u;
        let caps_pill_w = 196.0 * u;
        let caps_pill_h = 30.0 * u;
        let caps_cy = field_cy + field_h * 0.5 + 27.0 * u;
        if ui.caps {
            let mut fill = pal.warning.to_linear();
            fill[3] *= 0.16;
            let mut border = pal.warning.to_linear();
            border[3] *= 0.55;
            rects.push(rect_instance(
                (field_cx - caps_pill_w * 0.5) * scale,
                (caps_cy - caps_pill_h * 0.5) * scale,
                caps_pill_w * scale,
                caps_pill_h * scale,
                caps_pill_h * 0.5 * scale,
                (1.0 * u * scale).max(1.0),
                fill,
                border,
            ));
        }

        if !rects.is_empty() {
            let bytes: &[u8] = bytemuck::cast_slice(&rects);
            self.queue.write_buffer(&self.rect_instances, 0, bytes);
        }

        // ---- text specs (logical px, centered) ----
        let mut specs: Vec<TextSpec> = Vec::with_capacity(8);
        specs.push(TextSpec {
            text: ui.clock.clone(),
            font: self.theme.font_clock.clone(),
            size: cfg.clock.size * u,
            weight: cfg.typography.clock_weight,
            tracking: cfg.typography.clock_tracking,
            color: pal.clock,
            cx: cfg.clock.x * logical_w,
            cy: cfg.clock.y * logical_h,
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
                color: pal.date,
                cx: cfg.date.x * logical_w,
                cy: cfg.date.y * logical_h,
            });
        }
        if cfg.user.show && !ui.user.is_empty() {
            specs.push(TextSpec {
                text: ui.user.to_uppercase(),
                font: self.theme.font_ui.clone(),
                size: cfg.user.size * u,
                weight: cfg.typography.ui_weight,
                tracking: cfg.typography.user_tracking,
                color: pal.user,
                cx: cfg.user.x * logical_w + shake,
                cy: cfg.user.y * logical_h,
            });
        }
        if !ui.input.is_empty() {
            let (color, size, tracking) = if ui.input_placeholder {
                (pal.placeholder, pcfg.input_size * 0.62 * u, 0.02)
            } else {
                (pal.input, pcfg.input_size * u, 0.24)
            };
            specs.push(TextSpec {
                text: ui.input.clone(),
                font: self.theme.font_ui.clone(),
                size,
                weight: cfg.typography.ui_weight,
                tracking,
                color,
                cx: field_cx,
                cy: field_cy,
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
                    color,
                    cx: cfg.status.x * logical_w + shake,
                    cy: cfg.status.y * logical_h,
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
                color: pal.warning,
                cx: field_cx,
                cy: caps_cy,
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
                        color: pal.hint,
                        cx: cfg.hint.x * logical_w,
                        cy: cfg.hint.y * logical_h,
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
                pass.set_pipeline(&self.rect_pipeline);
                pass.set_bind_group(0, &self.rect_bind, &[]);
                pass.set_vertex_buffer(0, self.rect_instances.slice(..));
                pass.draw(0..6, 0..rects.len() as u32);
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
            let center_x = spec.cx * scale;
            let half = center_x.min(view_w - center_x).max(1.0).min(view_w * 0.5);
            let width = (half * 2.0).max(8.0);
            buffer.set_size(Some(width), Some(line_h * 2.0));
            let attrs = Attrs::new()
                .family(Family::Name(&spec.font))
                .weight(Weight(spec.weight.clamp(1, 1000)))
                .letter_spacing(spec.tracking);
            buffer.set_text(
                &spec.text,
                &attrs,
                Shaping::Advanced,
                Some(Align::Center),
            );
            buffer.shape_until_scroll(&mut self.font_system, false);
            let top = spec.cy * scale - line_h * 0.5;
            out.push(PreparedText {
                buffer,
                left: (center_x - half).clamp(0.0, view_w),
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
    cx: f32,
    cy: f32,
}

struct PreparedText {
    buffer: Buffer,
    left: f32,
    top: f32,
    color: Color,
}

#[allow(clippy::too_many_arguments)]
fn rect_instance(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    border_width: f32,
    fill: [f32; 4],
    border: [f32; 4],
) -> RectInstance {
    RectInstance {
        rect: [x, y, w, h],
        params: [radius, border_width, 0.0, 0.0],
        fill,
        border,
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
