//! A low-level wgpu renderer for the QML scene graph.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::mem::size_of;
use std::sync::mpsc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, Style, SwashCache,
    SwashContent, Weight,
};
use wgpu::util::DeviceExt;

use crate::error::{Error, Result};
use crate::scene::{GradientData, GradientStopData, ImageData, Rect, Scene, SceneItem, SceneText};

const RECT_SHADER: &str = r#"
struct Globals {
    resolution: vec2<f32>,
    padding: vec2<f32>,
};
@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var gradient_texture: texture_2d<f32>;
@group(1) @binding(1) var gradient_sampler: sampler;

struct Instance {
    @location(1) rect: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) params: vec4<f32>, // radius, opacity, clip-enabled, unused
    @location(4) clip: vec4<f32>,
    @location(5) transform0: vec4<f32>, // a, b, c, d
    @location(6) transform1: vec4<f32>, // e, f, gradient-v, horizontal
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) params: vec4<f32>,
    @location(3) clip: vec4<f32>,
    @location(4) rect: vec4<f32>,
    @location(5) local: vec2<f32>,
    @location(6) gradient_row: f32,
    @location(7) gradient_horizontal: f32,
};

@vertex
fn vs_main(@location(0) pos: vec2<f32>, instance: Instance) -> VsOut {
    var out: VsOut;
    let local = instance.rect.xy + pos * instance.rect.zw;
    let world = vec2<f32>(
        instance.transform0.x * local.x + instance.transform0.z * local.y + instance.transform1.x,
        instance.transform0.y * local.x + instance.transform0.w * local.y + instance.transform1.y
    );
    let ndc = vec2<f32>(
        world.x / globals.resolution.x * 2.0 - 1.0,
        1.0 - world.y / globals.resolution.y * 2.0
    );
    out.position = vec4<f32>(ndc, 0.0, 1.0);
    out.world = world;
    out.color = instance.color;
    out.params = instance.params;
    out.clip = instance.clip;
    out.rect = instance.rect;
    out.local = local;
    out.gradient_row = instance.transform1.z;
    out.gradient_horizontal = instance.transform1.w;
    return out;
}

fn rounded_box(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(radius);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - radius;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.params.z > 0.5) {
        if (in.world.x < in.clip.x || in.world.y < in.clip.y ||
            in.world.x > in.clip.x + in.clip.z || in.world.y > in.clip.y + in.clip.w) {
            discard;
        }
    }
    let center = in.rect.xy + in.rect.zw * 0.5;
    let half_size = in.rect.zw * 0.5;
    let radius = min(in.params.x, min(half_size.x, half_size.y));
    let d = rounded_box(in.local - center, half_size, radius);
    if (d > 0.0) {
        discard;
    }
    let t = select(
        (in.local.y - in.rect.y) / max(in.rect.w, 0.0001),
        (in.local.x - in.rect.x) / max(in.rect.z, 0.0001),
        in.gradient_horizontal > 0.5
    );
    let sampled = textureSample(
        gradient_texture,
        gradient_sampler,
        vec2<f32>(clamp(t, 0.0, 1.0), in.gradient_row)
    );
    let fill = select(in.color, sampled, in.params.w > 0.5);
    return vec4<f32>(fill.rgb, fill.a * in.params.y);
}
"#;

const SHADER_EFFECT_PRELUDE: &str = r#"
struct ShaderGlobals {
    resolution: vec4<f32>,
    time: f32,
    padding0: f32,
    padding1: f32,
    padding2: f32,
};
@group(0) @binding(0) var<uniform> u: ShaderGlobals;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>
) -> VsOut {
    var out: VsOut;
    let ndc = vec2<f32>(
        position.x / u.resolution.x * 2.0 - 1.0,
        1.0 - position.y / u.resolution.y * 2.0
    );
    out.position = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}
"#;

const TEXT_SHADER: &str = r#"
struct Globals {
    resolution: vec2<f32>,
    padding: vec2<f32>,
};
@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var glyph_atlas: texture_2d<f32>;
@group(1) @binding(1) var glyph_sampler: sampler;

struct VsIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) clip: vec4<f32>,
    @location(4) mode: f32,
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world: vec2<f32>,
    @location(3) @interpolate(flat) clip: vec4<f32>,
    @location(4) @interpolate(flat) mode: f32,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    let ndc = vec2<f32>(
        in.pos.x / globals.resolution.x * 2.0 - 1.0,
        1.0 - in.pos.y / globals.resolution.y * 2.0
    );
    out.position = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.world = in.pos;
    out.clip = in.clip;
    out.mode = in.mode;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (
        in.world.x < in.clip.x || in.world.y < in.clip.y
        || in.world.x > in.clip.z || in.world.y > in.clip.w
    ) {
        discard;
    }
    if (in.mode < 0.5) {
        let mask = textureSample(glyph_atlas, glyph_sampler, in.uv).a;
        return vec4<f32>(in.color.rgb, in.color.a * mask);
    }
    if (in.mode < 1.5) {
        let sample = textureSample(glyph_atlas, glyph_sampler, in.uv);
        return vec4<f32>(sample.rgb * in.color.rgb, sample.a * in.color.a);
    }
    return in.color;
}
"#;

const IMAGE_SHADER: &str = r#"
struct Globals {
    resolution: vec2<f32>,
    padding: vec2<f32>,
};
@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var image_texture: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct VsIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) clip: vec4<f32>,
    @location(3) opacity: f32,
};

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world: vec2<f32>,
    @location(2) clip: vec4<f32>,
    @location(3) opacity: f32,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    let ndc = vec2<f32>(
        in.pos.x / globals.resolution.x * 2.0 - 1.0,
        1.0 - in.pos.y / globals.resolution.y * 2.0
    );
    out.position = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = in.uv;
    out.world = in.pos;
    out.clip = in.clip;
    out.opacity = in.opacity;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.clip.z > 0.0) {
        if (in.world.x < in.clip.x || in.world.y < in.clip.y ||
            in.world.x > in.clip.x + in.clip.z || in.world.y > in.clip.y + in.clip.w) {
            discard;
        }
    }
    let color = textureSample(image_texture, image_sampler, in.uv);
    return vec4<f32>(color.rgb, color.a * in.opacity);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Default)]
struct Globals {
    resolution: [f32; 2],
    padding: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Default)]
struct ShaderGlobals {
    resolution: [f32; 4],
    time: f32,
    padding: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ShaderEffectVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Default)]
struct RectInstance {
    rect: [f32; 4],
    color: [f32; 4],
    params: [f32; 4],
    clip: [f32; 4],
    transform: [f32; 4],
    translation: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ImageVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    clip: [f32; 4],
    opacity: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TextShapeKey {
    text: String,
    font_size: u32,
    family: String,
    bold: bool,
    italic: bool,
    wrap_width: u32,
    alignment: i32,
}

struct PreparedTextLayout<'a> {
    key: TextShapeKey,
    buffer: Buffer,
    left: f32,
    top: f32,
    text: &'a SceneText,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TextVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
    clip: [f32; 4],
    mode: f32,
    _padding: [f32; 3],
}

#[derive(Clone, Copy)]
struct AtlasGlyph {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    left: i32,
    top: i32,
    color: bool,
}

struct GlyphAtlas {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    size: u32,
    glyphs: HashMap<CacheKey, AtlasGlyph>,
    shelf_x: u32,
    shelf_y: u32,
    shelf_height: u32,
}

/// A renderer for QML scenes.  It owns pipelines and glyph atlases but not a
/// window or surface, so it can be embedded in any wgpu application.
pub struct WgpuRenderer {
    rect_pipeline: wgpu::RenderPipeline,
    rect_instance_buffer: wgpu::Buffer,
    rect_instance_capacity: usize,
    image_pipeline: wgpu::RenderPipeline,
    image_vertex_buffer: wgpu::Buffer,
    image_vertex_capacity: usize,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    image_bind_group_layout: wgpu::BindGroupLayout,
    image_sampler: wgpu::Sampler,
    gradient_bind_group_layout: wgpu::BindGroupLayout,
    gradient_sampler: wgpu::Sampler,
    gradient_texture: wgpu::Texture,
    gradient_view: wgpu::TextureView,
    gradient_bind_group: wgpu::BindGroup,
    gradient_capacity: u32,
    shader_bind_group_layout: wgpu::BindGroupLayout,
    shader_uniform_buffer: wgpu::Buffer,
    shader_bind_group: wgpu::BindGroup,
    shader_vertex_buffer: wgpu::Buffer,
    shader_vertex_capacity: usize,
    shader_pipelines: HashMap<u64, wgpu::RenderPipeline>,
    shader_start: Instant,
    quad_buffer: wgpu::Buffer,
    font_system: FontSystem,
    swash_cache: SwashCache,
    glyph_atlas: GlyphAtlas,
    text_pipeline: wgpu::RenderPipeline,
    text_vertex_buffer: wgpu::Buffer,
    text_vertex_capacity: usize,
    text_cache: HashMap<TextShapeKey, Buffer>,
    format: wgpu::TextureFormat,
}

impl GlyphAtlas {
    fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("qmlrs glyph atlas layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("qmlrs glyph sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let size = 1024;
        let (texture, view, bind_group) = create_glyph_texture(device, size, &layout, &sampler);
        Self {
            texture,
            view,
            bind_group,
            layout,
            sampler,
            size,
            glyphs: HashMap::new(),
            shelf_x: 0,
            shelf_y: 0,
            shelf_height: 0,
        }
    }

    fn grow(&mut self, device: &wgpu::Device) -> bool {
        if self.size >= 4096 {
            return false;
        }
        self.size *= 2;
        let (texture, view, bind_group) =
            create_glyph_texture(device, self.size, &self.layout, &self.sampler);
        self.texture = texture;
        self.view = view;
        self.bind_group = bind_group;
        self.glyphs.clear();
        self.shelf_x = 0;
        self.shelf_y = 0;
        self.shelf_height = 0;
        true
    }

    fn ensure_glyph(
        &mut self,
        queue: &wgpu::Queue,
        font_system: &mut FontSystem,
        cache: &mut SwashCache,
        key: CacheKey,
    ) -> Option<AtlasGlyph> {
        if let Some(glyph) = self.glyphs.get(&key) {
            return Some(*glyph);
        }
        let image = cache.get_image(font_system, key).as_ref()?;
        let width = image.placement.width;
        let height = image.placement.height;
        if width == 0 || height == 0 {
            let glyph = AtlasGlyph {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                left: image.placement.left,
                top: image.placement.top,
                color: false,
            };
            self.glyphs.insert(key, glyph);
            return Some(glyph);
        }

        const PADDING: u32 = 1;
        let allocation_width = width + PADDING * 2;
        let allocation_height = height + PADDING * 2;
        if self.shelf_x + allocation_width > self.size {
            self.shelf_x = 0;
            self.shelf_y += self.shelf_height;
            self.shelf_height = 0;
        }
        if self.shelf_y + allocation_height > self.size {
            return None;
        }

        let glyph = AtlasGlyph {
            x: self.shelf_x + PADDING,
            y: self.shelf_y + PADDING,
            width,
            height,
            left: image.placement.left,
            top: image.placement.top,
            color: matches!(image.content, SwashContent::Color),
        };

        let pixel_count = (width * height) as usize;
        let mut pixels = vec![0u8; pixel_count * 4];
        match image.content {
            SwashContent::Color => {
                let copy = image.data.len().min(pixels.len());
                pixels[..copy].copy_from_slice(&image.data[..copy]);
            }
            _ => {
                let channels = (image.data.len() / pixel_count.max(1)).max(1);
                for index in 0..pixel_count {
                    let alpha = image.data[index * channels];
                    pixels[index * 4] = 255;
                    pixels[index * 4 + 1] = 255;
                    pixels[index * 4 + 2] = 255;
                    pixels[index * 4 + 3] = alpha;
                }
            }
        }
        write_glyph_pixels(
            queue,
            &self.texture,
            glyph.x,
            glyph.y,
            width,
            height,
            &pixels,
        );

        self.shelf_x += allocation_width;
        self.shelf_height = self.shelf_height.max(allocation_height);
        self.glyphs.insert(key, glyph);
        Some(glyph)
    }
}

fn create_glyph_texture(
    device: &wgpu::Device,
    size: u32,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
) -> (wgpu::Texture, wgpu::TextureView, wgpu::BindGroup) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("qmlrs glyph atlas"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("qmlrs glyph atlas bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    (texture, view, bind_group)
}

fn write_glyph_pixels(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    pixels: &[u8],
) {
    let unpadded_row = width * 4;
    let padded_row = unpadded_row.div_ceil(256) * 256;
    let mut padded = vec![0u8; (padded_row * height) as usize];
    for row in 0..height as usize {
        let source = row * unpadded_row as usize;
        let destination = row * padded_row as usize;
        padded[destination..destination + unpadded_row as usize]
            .copy_from_slice(&pixels[source..source + unpadded_row as usize]);
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        &padded,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(padded_row),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

impl WgpuRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qmlrs globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("qmlrs globals layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("qmlrs globals bind group"),
            layout: &uniform_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let gradient_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("qmlrs gradient texture layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let gradient_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("qmlrs gradient sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let gradient_capacity = 1u32;
        let (gradient_texture, gradient_view, gradient_bind_group) = create_gradient_texture(
            device,
            queue,
            &gradient_bind_group_layout,
            &gradient_sampler,
            gradient_capacity,
        );
        let rect_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("qmlrs rect shader"),
            source: wgpu::ShaderSource::Wgsl(RECT_SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("qmlrs rect pipeline layout"),
            bind_group_layouts: &[&uniform_bind_group_layout, &gradient_bind_group_layout],
            push_constant_ranges: &[],
        });

        let vertex_attributes = wgpu::vertex_attr_array![0 => Float32x2];
        let instance_attributes = wgpu::vertex_attr_array![
            1 => Float32x4,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4,
            5 => Float32x4,
            6 => Float32x4
        ];
        let rect_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("qmlrs rect pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &rect_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: 8,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &vertex_attributes,
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: size_of::<RectInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &instance_attributes,
                    },
                ],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &rect_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });

        let image_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("qmlrs image shader"),
            source: wgpu::ShaderSource::Wgsl(IMAGE_SHADER.into()),
        });
        let image_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("qmlrs image texture layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let image_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("qmlrs image pipeline layout"),
                bind_group_layouts: &[&uniform_bind_group_layout, &image_bind_group_layout],
                push_constant_ranges: &[],
            });
        let image_attributes = wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x2,
            2 => Float32x4,
            3 => Float32
        ];
        let image_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("qmlrs image pipeline"),
            layout: Some(&image_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &image_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: size_of::<ImageVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &image_attributes,
                }],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &image_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });

        let quad_vertices: [[f32; 2]; 6] = [
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
        ];
        let quad_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("qmlrs quad"),
            contents: bytemuck::cast_slice(&quad_vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let rect_instance_capacity = 4096;
        let rect_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qmlrs rect instances"),
            size: (rect_instance_capacity * size_of::<RectInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let image_vertex_capacity = 4096;
        let image_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qmlrs image vertices"),
            size: (image_vertex_capacity * size_of::<ImageVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let shader_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("qmlrs shader effect globals layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let shader_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qmlrs shader effect globals"),
            size: size_of::<ShaderGlobals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shader_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("qmlrs shader effect globals bind group"),
            layout: &shader_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: shader_uniform_buffer.as_entire_binding(),
            }],
        });
        let shader_vertex_capacity = 4096;
        let shader_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qmlrs shader effect vertices"),
            size: (shader_vertex_capacity * size_of::<ShaderEffectVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let image_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("qmlrs image sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let font_system = FontSystem::new();
        let swash_cache = SwashCache::new();
        let glyph_atlas = GlyphAtlas::new(device);

        let text_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("qmlrs text shader"),
            source: wgpu::ShaderSource::Wgsl(TEXT_SHADER.into()),
        });
        let text_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("qmlrs text pipeline layout"),
            bind_group_layouts: &[&uniform_bind_group_layout, &glyph_atlas.layout],
            push_constant_ranges: &[],
        });
        let text_attributes = wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x2,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32
        ];
        let text_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("qmlrs text pipeline"),
            layout: Some(&text_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &text_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: size_of::<TextVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &text_attributes,
                }],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &text_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        let text_vertex_capacity = 4096;
        let text_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qmlrs text vertices"),
            size: (text_vertex_capacity * size_of::<TextVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Ok(Self {
            rect_pipeline,
            rect_instance_buffer,
            rect_instance_capacity,
            image_pipeline,
            image_vertex_buffer,
            image_vertex_capacity,
            uniform_buffer,
            uniform_bind_group,
            image_bind_group_layout,
            image_sampler,
            gradient_bind_group_layout,
            gradient_sampler,
            gradient_texture,
            gradient_view,
            gradient_bind_group,
            gradient_capacity,
            shader_bind_group_layout,
            shader_uniform_buffer,
            shader_bind_group,
            shader_vertex_buffer,
            shader_vertex_capacity,
            shader_pipelines: HashMap::new(),
            shader_start: Instant::now(),
            quad_buffer,
            font_system,
            swash_cache,
            glyph_atlas,
            text_pipeline,
            text_vertex_buffer,
            text_vertex_capacity,
            text_cache: HashMap::new(),
            format,
        })
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        scene: &Scene,
    ) -> Result<()> {
        let globals = Globals {
            resolution: [width as f32, height as f32],
            padding: [0.0; 2],
        };
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&globals));

        let mut rect_instances = Vec::new();
        let mut gradients = Vec::new();
        let mut image_vertices = Vec::new();
        let mut shader_vertices = Vec::new();
        let mut shader_batches: Vec<(usize, usize, u64, String)> = Vec::new();
        let mut image_batches: Vec<(usize, usize, wgpu::BindGroup)> = Vec::new();
        let mut image_textures = Vec::new();
        let mut text_items = Vec::new();

        for item in &scene.items {
            match item {
                SceneItem::Rect {
                    bounds,
                    color,
                    radius,
                    clip,
                    opacity,
                    transform,
                    gradient,
                    ..
                } => {
                    let color = color.to_linear();
                    let (gradient_enabled, gradient_row, horizontal) =
                        if let Some(gradient) = gradient {
                            gradients.push(gradient.clone());
                            (1.0, gradients.len() as f32, gradient.horizontal)
                        } else {
                            (0.0, 0.0, false)
                        };
                    rect_instances.push(RectInstance {
                        rect: bounds_array(*bounds),
                        color,
                        params: [*radius, *opacity, 0.0, gradient_enabled],
                        clip: [0.0; 4],
                        transform: [
                            transform.m[0],
                            transform.m[1],
                            transform.m[2],
                            transform.m[3],
                        ],
                        translation: [
                            transform.m[4],
                            transform.m[5],
                            gradient_row,
                            if horizontal { 1.0 } else { 0.0 },
                        ],
                    });
                    if let Some(clip) = clip {
                        if let Some(last) = rect_instances.last_mut() {
                            last.params[2] = 1.0;
                            last.clip = clip_array(*clip);
                        }
                    }
                }
                SceneItem::Image {
                    bounds,
                    image,
                    fill_mode,
                    clip,
                    opacity,
                    transform,
                    ..
                } => {
                    let start = image_vertices.len();
                    push_image_vertices(
                        &mut image_vertices,
                        *bounds,
                        *fill_mode,
                        image,
                        *clip,
                        *opacity,
                        *transform,
                    );
                    let texture = create_image_texture(device, queue, image);
                    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("qmlrs image bind group"),
                        layout: &self.image_bind_group_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::TextureView(&texture.1),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Sampler(&self.image_sampler),
                            },
                        ],
                    });
                    image_textures.push(texture);
                    image_batches.push((start, image_vertices.len() - start, bind_group));
                }
                SceneItem::ShaderEffect {
                    bounds,
                    fragment_shader,
                    color,
                    opacity,
                    transform,
                    ..
                } => {
                    let start = shader_vertices.len();
                    push_shader_effect_vertices(
                        &mut shader_vertices,
                        *bounds,
                        *transform,
                        *color,
                        *opacity,
                    );
                    let mut hasher = DefaultHasher::new();
                    fragment_shader.hash(&mut hasher);
                    shader_batches.push((
                        start,
                        shader_vertices.len() - start,
                        hasher.finish(),
                        fragment_shader.clone(),
                    ));
                }
                SceneItem::Text { text, .. } => text_items.push(text),
            }
        }

        for (_, _, hash, source) in &shader_batches {
            self.ensure_shader_pipeline(device, *hash, source)?;
        }
        let shader_globals = ShaderGlobals {
            resolution: [width as f32, height as f32, 0.0, 0.0],
            time: self.shader_start.elapsed().as_secs_f32(),
            padding: [0.0; 3],
        };
        queue.write_buffer(
            &self.shader_uniform_buffer,
            0,
            bytemuck::bytes_of(&shader_globals),
        );
        if shader_vertices.len() > self.shader_vertex_capacity {
            self.shader_vertex_capacity = shader_vertices.len().next_power_of_two();
            self.shader_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("qmlrs shader effect vertices"),
                size: (self.shader_vertex_capacity * size_of::<ShaderEffectVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !shader_vertices.is_empty() {
            queue.write_buffer(
                &self.shader_vertex_buffer,
                0,
                bytemuck::cast_slice(&shader_vertices),
            );
        }

        let gradient_height = gradients.len() as u32 + 1;
        if gradient_height > self.gradient_capacity {
            self.gradient_capacity = gradient_height.next_power_of_two();
            let (texture, view, bind_group) = create_gradient_texture(
                device,
                queue,
                &self.gradient_bind_group_layout,
                &self.gradient_sampler,
                self.gradient_capacity,
            );
            self.gradient_texture = texture;
            self.gradient_view = view;
            self.gradient_bind_group = bind_group;
        }
        if !gradients.is_empty() {
            let gradient_pixels = build_gradient_atlas(&gradients);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.gradient_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &gradient_pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(256 * 4),
                    rows_per_image: Some(gradient_height),
                },
                wgpu::Extent3d {
                    width: 256,
                    height: gradient_height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let gradient_height_f = self.gradient_capacity as f32;
        for instance in &mut rect_instances {
            if instance.params[3] > 0.5 {
                instance.translation[2] = (instance.translation[2] + 0.5) / gradient_height_f;
            }
        }

        if rect_instances.len() > self.rect_instance_capacity {
            self.rect_instance_capacity = rect_instances.len().next_power_of_two();
            self.rect_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("qmlrs rect instances"),
                size: (self.rect_instance_capacity * size_of::<RectInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !rect_instances.is_empty() {
            queue.write_buffer(
                &self.rect_instance_buffer,
                0,
                bytemuck::cast_slice(&rect_instances),
            );
        }
        if image_vertices.len() > self.image_vertex_capacity {
            self.image_vertex_capacity = image_vertices.len().next_power_of_two();
            self.image_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("qmlrs image vertices"),
                size: (self.image_vertex_capacity * size_of::<ImageVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !image_vertices.is_empty() {
            queue.write_buffer(
                &self.image_vertex_buffer,
                0,
                bytemuck::cast_slice(&image_vertices),
            );
        }

        let text_vertex_count = self.prepare_text(device, queue, text_items, width, height)?;

        let background = scene.background.to_linear();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("qmlrs frame"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("qmlrs scene pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: background[0] as f64,
                            g: background[1] as f64,
                            b: background[2] as f64,
                            a: background[3] as f64,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            if !rect_instances.is_empty() {
                pass.set_pipeline(&self.rect_pipeline);
                pass.set_bind_group(0, &self.uniform_bind_group, &[]);
                pass.set_bind_group(1, &self.gradient_bind_group, &[]);
                pass.set_vertex_buffer(0, self.quad_buffer.slice(..));
                pass.set_vertex_buffer(1, self.rect_instance_buffer.slice(..));
                pass.draw(0..6, 0..rect_instances.len() as u32);
            }
            if !image_batches.is_empty() {
                pass.set_pipeline(&self.image_pipeline);
                pass.set_bind_group(0, &self.uniform_bind_group, &[]);
                pass.set_vertex_buffer(0, self.image_vertex_buffer.slice(..));
                for (start, count, bind_group) in &image_batches {
                    pass.set_bind_group(1, bind_group, &[]);
                    pass.draw(*start as u32..(*start + *count) as u32, 0..1);
                }
            }
            if !shader_batches.is_empty() {
                pass.set_bind_group(0, &self.shader_bind_group, &[]);
                pass.set_vertex_buffer(0, self.shader_vertex_buffer.slice(..));
                for (start, count, hash, _) in &shader_batches {
                    if let Some(pipeline) = self.shader_pipelines.get(hash) {
                        pass.set_pipeline(pipeline);
                        pass.draw(*start as u32..(*start + *count) as u32, 0..1);
                    }
                }
            }
            if text_vertex_count > 0 {
                pass.set_pipeline(&self.text_pipeline);
                pass.set_bind_group(0, &self.uniform_bind_group, &[]);
                pass.set_bind_group(1, &self.glyph_atlas.bind_group, &[]);
                pass.set_vertex_buffer(0, self.text_vertex_buffer.slice(..));
                pass.draw(0..text_vertex_count as u32, 0..1);
            }
        }
        queue.submit(Some(encoder.finish()));
        drop(image_textures);
        Ok(())
    }

    fn ensure_shader_pipeline(
        &mut self,
        device: &wgpu::Device,
        hash: u64,
        source: &str,
    ) -> Result<()> {
        if self.shader_pipelines.contains_key(&hash) {
            return Ok(());
        }
        let source = format!("{SHADER_EFFECT_PRELUDE}\n{source}");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("qmlrs shader effect"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("qmlrs shader effect layout"),
            bind_group_layouts: &[&self.shader_bind_group_layout],
            push_constant_ranges: &[],
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x2,
            2 => Float32x4
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("qmlrs shader effect pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: size_of::<ShaderEffectVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                }],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        self.shader_pipelines.insert(hash, pipeline);
        Ok(())
    }

    fn prepare_text(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        text_items: Vec<&SceneText>,
        width: u32,
        height: u32,
    ) -> Result<usize> {
        let mut cache = std::mem::take(&mut self.text_cache);
        let mut layouts = Vec::new();

        for text in text_items {
            if text.text.is_empty() && text.cursor.is_none() {
                continue;
            }
            let font_size = text.font_size.max(1.0);
            let line_height = (font_size * 1.25).max(1.0);
            let wrap_width = if text.wrap_mode != 0 && text.bounds.width > 0.0 {
                Some(text.bounds.width)
            } else {
                None
            };
            let key = TextShapeKey {
                text: text.text.clone(),
                font_size: font_size.to_bits(),
                family: text.font_family.clone(),
                bold: text.bold,
                italic: text.italic,
                wrap_width: wrap_width.map(f32::to_bits).unwrap_or(0),
                alignment: text.horizontal_alignment,
            };
            let buffer = if let Some(buffer) = cache.remove(&key) {
                buffer
            } else {
                let metrics = Metrics::new(font_size, line_height);
                let mut buffer = Buffer::new(&mut self.font_system, metrics);
                buffer.set_size(&mut self.font_system, wrap_width, None);
                let family = match text.font_family.as_str() {
                    "" | "sans-serif" | "Sans" => Family::SansSerif,
                    "serif" => Family::Serif,
                    "monospace" => Family::Monospace,
                    other => Family::Name(other),
                };
                let mut attrs = Attrs::new().family(family);
                if text.bold {
                    attrs = attrs.weight(Weight::BOLD);
                }
                if text.italic {
                    attrs = attrs.style(Style::Italic);
                }
                let align = match text.horizontal_alignment & 0xF {
                    2 => Some(Align::Right),
                    4 => Some(Align::Center),
                    8 => Some(Align::Justified),
                    _ => Some(Align::Left),
                };
                buffer.set_rich_text(
                    &mut self.font_system,
                    [(text.text.as_str(), attrs.clone())],
                    &attrs,
                    Shaping::Advanced,
                    align,
                );
                buffer.shape_until_scroll(&mut self.font_system, false);
                buffer
            };
            let mut text_width: f32 = 0.0;
            let mut lines = 0usize;
            for run in buffer.layout_runs() {
                text_width = text_width.max(run.line_w);
                lines += 1;
            }
            if lines == 0 {
                lines = 1;
            }
            let text_height = lines as f32 * line_height;
            let horizontal_shift = if wrap_width.is_none() {
                match text.horizontal_alignment & 0xF {
                    2 => (text.bounds.width - text_width).max(0.0),
                    4 => ((text.bounds.width - text_width) / 2.0).max(0.0),
                    _ => 0.0,
                }
            } else {
                0.0
            };
            let vertical_shift = if text.vertical_alignment & 0x40 != 0 {
                (text.bounds.height - text_height).max(0.0)
            } else if text.vertical_alignment & 0x80 != 0 {
                ((text.bounds.height - text_height) / 2.0).max(0.0)
            } else {
                0.0
            };
            layouts.push(PreparedTextLayout {
                key,
                buffer,
                left: text.bounds.x + horizontal_shift,
                top: text.bounds.y + vertical_shift,
                text,
            });
        }

        let vertices = loop {
            if let Some(vertices) = self.build_text_vertices(&layouts, width, height, queue) {
                break vertices;
            }
            if !self.glyph_atlas.grow(device) {
                break Vec::new();
            }
        };

        if cache.len() + layouts.len() > 512 {
            cache.clear();
        }
        for layout in layouts.drain(..) {
            cache.insert(layout.key, layout.buffer);
        }
        self.text_cache = cache;

        if vertices.len() > self.text_vertex_capacity {
            self.text_vertex_capacity = vertices.len().next_power_of_two();
            self.text_vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("qmlrs text vertices"),
                size: (self.text_vertex_capacity * size_of::<TextVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !vertices.is_empty() {
            queue.write_buffer(&self.text_vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        }
        Ok(vertices.len())
    }

    fn build_text_vertices(
        &mut self,
        layouts: &[PreparedTextLayout<'_>],
        width: u32,
        height: u32,
        queue: &wgpu::Queue,
    ) -> Option<Vec<TextVertex>> {
        let mut vertices = Vec::new();
        let page_clip = Rect::new(0.0, 0.0, width as f32, height as f32);

        for layout in layouts {
            let text = layout.text;
            let clip = text.clip.unwrap_or(page_clip);
            let clip_array = [clip.x, clip.y, clip.right(), clip.bottom()];
            let [r, g, b, a] = text.color.to_linear();
            let color = [r, g, b, a * text.opacity];
            let [sr, sg, sb, sa] = text.selection_color.to_linear();
            let selection_color = [sr, sg, sb, sa * text.opacity];
            let [cr, cg, cb, _] = text.color.to_linear();
            let cursor_color = [cr, cg, cb, text.opacity];
            let selection = text.selection.map(|(start, end)| {
                (
                    char_to_byte(&text.text, start),
                    char_to_byte(&text.text, end),
                )
            });
            let line_starts = line_char_starts(&layout.buffer);

            if let Some((selection_start, selection_end)) = selection {
                for run in layout.buffer.layout_runs() {
                    let line_start = line_starts.get(run.line_i).copied().unwrap_or(0);
                    for glyph in run.glyphs {
                        let start = glyph.start.min(run.text.len());
                        let end = glyph.end.min(run.text.len());
                        let glyph_start = line_start + run.text[..start].chars().count();
                        let glyph_end = line_start + run.text[..end].chars().count();
                        if glyph_start < selection_end && glyph_end > selection_start {
                            push_text_quad(
                                text.transform,
                                TextQuad {
                                    rect: [
                                        layout.left + glyph.x,
                                        layout.top + run.line_top,
                                        layout.left + glyph.x + glyph.w,
                                        layout.top + run.line_top + run.line_height,
                                    ],
                                    uv: [[0.0, 0.0]; 4],
                                    color: selection_color,
                                    clip: clip_array,
                                    mode: 2.0,
                                },
                                &mut vertices,
                            );
                        }
                    }
                }
            }

            for run in layout.buffer.layout_runs() {
                for glyph in run.glyphs {
                    let physical = glyph.physical((layout.left, layout.top), 1.0);
                    let atlas = self.glyph_atlas.ensure_glyph(
                        queue,
                        &mut self.font_system,
                        &mut self.swash_cache,
                        physical.cache_key,
                    )?;
                    if atlas.width == 0 || atlas.height == 0 {
                        continue;
                    }
                    let x0 = physical.x as f32 + atlas.left as f32;
                    let y0 = physical.y as f32 + run.line_y.round() - atlas.top as f32;
                    let x1 = x0 + atlas.width as f32;
                    let y1 = y0 + atlas.height as f32;
                    let size = self.glyph_atlas.size as f32;
                    let u0 = (atlas.x as f32 + 0.5) / size;
                    let v0 = (atlas.y as f32 + 0.5) / size;
                    let u1 = (atlas.x as f32 + atlas.width as f32 - 0.5) / size;
                    let v1 = (atlas.y as f32 + atlas.height as f32 - 0.5) / size;
                    push_text_quad(
                        text.transform,
                        TextQuad {
                            rect: [x0, y0, x1, y1],
                            uv: [[u0, v0], [u1, v0], [u0, v1], [u1, v1]],
                            color,
                            clip: clip_array,
                            mode: if atlas.color { 1.0 } else { 0.0 },
                        },
                        &mut vertices,
                    );
                }
            }

            if let Some(cursor) = text.cursor {
                let caret = text
                    .carets
                    .iter()
                    .rfind(|caret| caret.index == cursor)
                    .or_else(|| {
                        text.carets
                            .iter()
                            .min_by_key(|caret| caret.index.abs_diff(cursor))
                    });
                if let Some(caret) = caret {
                    push_text_quad(
                        text.transform,
                        TextQuad {
                            rect: [
                                text.bounds.x + caret.x,
                                text.bounds.y + caret.y,
                                text.bounds.x + caret.x + 1.2,
                                text.bounds.y + caret.y + caret.line_height,
                            ],
                            uv: [[0.0, 0.0]; 4],
                            color: cursor_color,
                            clip: clip_array,
                            mode: 2.0,
                        },
                        &mut vertices,
                    );
                }
            }
        }
        Some(vertices)
    }
}

struct TextQuad {
    rect: [f32; 4],
    uv: [[f32; 2]; 4],
    color: [f32; 4],
    clip: [f32; 4],
    mode: f32,
}

fn push_text_quad(
    transform: crate::scene::Transform2D,
    quad: TextQuad,
    vertices: &mut Vec<TextVertex>,
) {
    let TextQuad {
        rect: [x0, y0, x1, y1],
        uv: [uv0, uv1, uv2, uv3],
        color,
        clip,
        mode,
    } = quad;
    let point = |x: f32, y: f32| {
        let (x, y) = transform.apply(x, y);
        [x, y]
    };
    let top_left = point(x0, y0);
    let top_right = point(x1, y0);
    let bottom_left = point(x0, y1);
    let bottom_right = point(x1, y1);
    let vertex = |pos: [f32; 2], uv: [f32; 2]| TextVertex {
        pos,
        uv,
        color,
        clip,
        mode,
        _padding: [0.0; 3],
    };
    vertices.extend_from_slice(&[
        vertex(top_left, uv0),
        vertex(top_right, uv1),
        vertex(bottom_left, uv2),
        vertex(top_right, uv1),
        vertex(bottom_right, uv3),
        vertex(bottom_left, uv2),
    ]);
}

fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(index, _)| index)
        .unwrap_or(text.len())
}

fn line_char_starts(buffer: &Buffer) -> Vec<usize> {
    let mut starts = Vec::with_capacity(buffer.lines.len());
    let mut offset = 0usize;
    for line in &buffer.lines {
        starts.push(offset);
        offset += line.text().chars().count() + 1;
    }
    starts
}

fn push_shader_effect_vertices(
    vertices: &mut Vec<ShaderEffectVertex>,
    bounds: Rect,
    transform: crate::scene::Transform2D,
    color: crate::Color,
    opacity: f32,
) {
    let [r, g, b, a] = color.to_linear();
    let color = [r, g, b, a * opacity];
    let point = |lx: f32, ly: f32, u: f32, v: f32| {
        let (x, y) = transform.apply(bounds.x + lx * bounds.width, bounds.y + ly * bounds.height);
        ShaderEffectVertex {
            pos: [x, y],
            uv: [u, v],
            color,
        }
    };
    vertices.extend_from_slice(&[
        point(0.0, 0.0, 0.0, 0.0),
        point(1.0, 0.0, 1.0, 0.0),
        point(0.0, 1.0, 0.0, 1.0),
        point(1.0, 0.0, 1.0, 0.0),
        point(1.0, 1.0, 1.0, 1.0),
        point(0.0, 1.0, 0.0, 1.0),
    ]);
}

fn create_gradient_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    rows: u32,
) -> (wgpu::Texture, wgpu::TextureView, wgpu::BindGroup) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("qmlrs gradient atlas"),
        size: wgpu::Extent3d {
            width: 256,
            height: rows.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let white_row = [255u8; 256 * 4];
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &white_row,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(256 * 4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 256,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("qmlrs gradient atlas bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    (texture, view, bind_group)
}

fn build_gradient_atlas(gradients: &[GradientData]) -> Vec<u8> {
    const WIDTH: usize = 256;
    let height = gradients.len() + 1;
    let mut pixels = vec![0u8; WIDTH * height * 4];
    for x in 0..WIDTH {
        let offset = x * 4;
        pixels[offset..offset + 4].copy_from_slice(&[255, 255, 255, 255]);
    }
    for (row, gradient) in gradients.iter().enumerate() {
        for x in 0..WIDTH {
            let t = x as f32 / (WIDTH - 1) as f32;
            let color = sample_gradient(&gradient.stops, t);
            let [r, g, b, a] = color.to_rgba8();
            let offset = ((row + 1) * WIDTH + x) * 4;
            pixels[offset..offset + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    pixels
}

fn sample_gradient(stops: &[GradientStopData], t: f32) -> crate::Color {
    let Some(first) = stops.first() else {
        return crate::Color::TRANSPARENT;
    };
    if t <= first.position {
        return first.color;
    }
    let Some(last) = stops.last() else {
        return first.color;
    };
    if t >= last.position {
        return last.color;
    }
    for pair in stops.windows(2) {
        let [a, b] = pair else {
            continue;
        };
        if t >= a.position && t <= b.position {
            let span = (b.position - a.position).max(f32::EPSILON);
            let local = (t - a.position) / span;
            return crate::Color::rgba(
                a.color.r + (b.color.r - a.color.r) * local,
                a.color.g + (b.color.g - a.color.g) * local,
                a.color.b + (b.color.b - a.color.b) * local,
                a.color.a + (b.color.a - a.color.a) * local,
            );
        }
    }
    last.color
}

fn bounds_array(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn clip_array(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn create_image_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    image: &ImageData,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("qmlrs image"),
        size: wgpu::Extent3d {
            width: image.width.max(1),
            height: image.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let width = image.width.max(1);
    let height = image.height.max(1);
    let bytes_per_row = align_to(width * 4, 256);
    let pixels = if bytes_per_row == width * 4 {
        image.pixels.clone()
    } else {
        let mut padded = vec![0u8; bytes_per_row as usize * height as usize];
        for row in 0..height as usize {
            let source = &image.pixels[row * width as usize * 4..(row + 1) * width as usize * 4];
            let target = &mut padded
                [row * bytes_per_row as usize..row * bytes_per_row as usize + source.len()];
            target.copy_from_slice(source);
        }
        padded
    };
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn push_image_vertices(
    vertices: &mut Vec<ImageVertex>,
    bounds: Rect,
    fill_mode: i32,
    image: &ImageData,
    clip: Option<Rect>,
    opacity: f32,
    transform: crate::scene::Transform2D,
) {
    let image_aspect = image.width.max(1) as f32 / image.height.max(1) as f32;
    let bounds_aspect = if bounds.height > 0.0 {
        bounds.width / bounds.height
    } else {
        1.0
    };
    let (mut x, mut y, mut width, mut height) = (bounds.x, bounds.y, bounds.width, bounds.height);
    let mut u0 = 0.0;
    let mut v0 = 0.0;
    let mut u1 = 1.0;
    let mut v1 = 1.0;
    if fill_mode == 1 {
        if image_aspect > bounds_aspect {
            height = bounds.width / image_aspect;
            y = bounds.y + (bounds.height - height) / 2.0;
        } else {
            width = bounds.height * image_aspect;
            x = bounds.x + (bounds.width - width) / 2.0;
        }
    } else if fill_mode == 2 {
        if image_aspect > bounds_aspect {
            width = bounds.height * image_aspect;
            x = bounds.x + (bounds.width - width) / 2.0;
            let visible = (bounds.width / width).clamp(0.0, 1.0);
            u0 = (1.0 - visible) / 2.0;
            u1 = 1.0 - u0;
        } else {
            height = bounds.width / image_aspect;
            y = bounds.y + (bounds.height - height) / 2.0;
            let visible = (bounds.height / height).clamp(0.0, 1.0);
            v0 = (1.0 - visible) / 2.0;
            v1 = 1.0 - v0;
        }
    }
    let clip = clip.map(clip_array).unwrap_or([0.0; 4]);
    let p = |lx: f32, ly: f32, u: f32, v: f32| {
        let (px, py) = transform.apply(x + lx * width, y + ly * height);
        ImageVertex {
            pos: [px, py],
            uv: [u, v],
            clip,
            opacity,
        }
    };
    vertices.extend_from_slice(&[
        p(0.0, 0.0, u0, v0),
        p(1.0, 0.0, u1, v0),
        p(0.0, 1.0, u0, v1),
        p(1.0, 0.0, u1, v0),
        p(1.0, 1.0, u1, v1),
        p(0.0, 1.0, u0, v1),
    ]);
}

/// A headless wgpu renderer that renders a [`Scene`] to an RGBA image.
pub struct HeadlessRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    renderer: WgpuRenderer,
    width: u32,
    height: u32,
}

impl HeadlessRenderer {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .map_err(|error| Error::Renderer(format!("no wgpu adapter: {error}")))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("qmlrs headless device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|error| Error::Renderer(format!("no wgpu device: {error}")))?;

        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("qmlrs headless target"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let padded_bytes_per_row = align_to(width.max(1) * 4, 256);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("qmlrs readback"),
            size: padded_bytes_per_row as u64 * height.max(1) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let renderer = WgpuRenderer::new(&device, &queue, format)?;
        Ok(Self {
            device,
            queue,
            texture,
            view,
            readback,
            renderer,
            width,
            height,
        })
    }

    /// Render a frame without reading it back.  This is the path used by the
    /// window host and is suitable for latency benchmarks.
    pub fn render_frame(&mut self, scene: &Scene) -> Result<()> {
        self.renderer.render(
            &self.device,
            &self.queue,
            &self.view,
            self.width,
            self.height,
            scene,
        )
    }

    /// Block until submitted GPU work has completed.
    pub fn synchronize(&self) -> Result<()> {
        self.device
            .poll(wgpu::PollType::Wait)
            .map_err(|error| Error::Renderer(error.to_string()))?;
        Ok(())
    }

    pub fn render(&mut self, scene: &Scene) -> Result<Vec<u8>> {
        self.renderer.render(
            &self.device,
            &self.queue,
            &self.view,
            self.width,
            self.height,
            scene,
        )?;
        let padded_bytes_per_row = align_to(self.width.max(1) * 4, 256);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("qmlrs readback encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(self.height.max(1)),
                },
            },
            wgpu::Extent3d {
                width: self.width.max(1),
                height: self.height.max(1),
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let (sender, receiver) = mpsc::channel();
        self.readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait)
            .map_err(|error| Error::Renderer(error.to_string()))?;
        receiver
            .recv()
            .map_err(|_| Error::Renderer("readback callback failed".to_string()))?
            .map_err(|error| Error::Renderer(error.to_string()))?;

        let mapped = self.readback.slice(..).get_mapped_range();
        let mut pixels = Vec::with_capacity((self.width * self.height * 4) as usize);
        for row in 0..self.height {
            let start = (row * padded_bytes_per_row) as usize;
            let end = start + (self.width * 4) as usize;
            pixels.extend_from_slice(&mapped[start..end]);
        }
        drop(mapped);
        self.readback.unmap();
        Ok(pixels)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

fn align_to(value: u32, alignment: u32) -> u32 {
    value.div_ceil(alignment) * alignment
}

// Keep these types referenced for documentation and feature-gated builds.
#[allow(dead_code)]
fn _unused(_: HashMap<u8, u8>, _: wgpu::Extent3d) {}
