//! A low-level wgpu renderer for the QML scene graph.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::mem::size_of;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, Style, Weight,
};
#[cfg(feature = "images")]
use image::ImageEncoder;
use wgpu::util::DeviceExt;

use crate::error::{Error, Result};
use crate::font::{GlyphRasterizer, RasterKind};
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
    @location(7) border: vec2<f32>, // border width, unused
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
    @location(8) border_width: f32,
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
    out.border_width = instance.border.x;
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
    var fill = in.color;
    if (in.params.w > 0.5) {
        let t = select(
            (in.local.y - in.rect.y) / max(in.rect.w, 0.0001),
            (in.local.x - in.rect.x) / max(in.rect.z, 0.0001),
            in.gradient_horizontal > 0.5
        );
        fill = textureSample(
            gradient_texture,
            gradient_sampler,
            vec2<f32>(clamp(t, 0.0, 1.0), in.gradient_row)
        );
    }
    if (in.params.x <= 0.0 && in.border_width <= 0.0) {
        return vec4<f32>(fill.rgb, fill.a * in.params.y);
    }
    let center = in.rect.xy + in.rect.zw * 0.5;
    let half_size = in.rect.zw * 0.5;
    let radius = min(in.params.x, min(half_size.x, half_size.y));
    let d = rounded_box(in.local - center, half_size, radius);
    if (d > 0.0) {
        discard;
    }
    if (in.border_width > 0.0) {
        let inner_half = max(half_size - vec2<f32>(in.border_width), vec2<f32>(0.0));
        let inner_radius = max(radius - in.border_width, 0.0);
        let inner_d = rounded_box(in.local - center, inner_half, inner_radius);
        if (inner_d < 0.0) {
            discard;
        }
    }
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

const TEXT_SHADER_SUBPIXEL: &str = r#"
enable dual_source_blending;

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

struct FsOut {
    @location(0) @blend_src(0) color: vec4<f32>,
    @location(0) @blend_src(1) coverage: vec4<f32>,
};

@fragment
fn fs_main(in: VsOut) -> FsOut {
    var out: FsOut;
    if (
        in.world.x < in.clip.x || in.world.y < in.clip.y
        || in.world.x > in.clip.z || in.world.y > in.clip.w
    ) {
        discard;
    }
    if (in.mode < 0.5) {
        let mask = textureSample(glyph_atlas, glyph_sampler, in.uv).a;
        out.color = vec4<f32>(in.color.rgb, 1.0);
        out.coverage = vec4<f32>(mask * in.color.a);
    } else if (in.mode < 1.5) {
        let sample = textureSample(glyph_atlas, glyph_sampler, in.uv);
        out.color = vec4<f32>(sample.rgb * in.color.rgb, 1.0);
        out.coverage = vec4<f32>(sample.a * in.color.a);
    } else if (in.mode < 2.5) {
        out.color = vec4<f32>(in.color.rgb, 1.0);
        out.coverage = vec4<f32>(in.color.a);
    } else {
        let sample = textureSample(glyph_atlas, glyph_sampler, in.uv);
        let cov = sample.rgb * in.color.a;
        out.color = vec4<f32>(in.color.rgb, 1.0);
        out.coverage = vec4<f32>(cov, (cov.r + cov.g + cov.b) / 3.0);
    }
    return out;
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
    border: [f32; 2],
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PreparedTextKey {
    text: String,
    font_size: u32,
    family: String,
    bold: bool,
    italic: bool,
    wrap_width: u32,
    horizontal_alignment: i32,
    vertical_alignment: i32,
    bounds: [u32; 4],
    color: [u32; 4],
    spans: Vec<(usize, usize, [u32; 4])>,
    opacity: u32,
    transform: [u32; 6],
    clip: Option<[u32; 4]>,
    cursor: Option<usize>,
    selection: Option<(usize, usize)>,
    selection_color: [u32; 4],
    carets: Vec<(usize, u32, u32, u32)>,
    width: u32,
    height: u32,
    scale: u32,
}

fn color_bits(color: crate::value::Color) -> [u32; 4] {
    [
        color.r.to_bits(),
        color.g.to_bits(),
        color.b.to_bits(),
        color.a.to_bits(),
    ]
}

fn rect_bits(rect: Rect) -> [u32; 4] {
    [
        rect.x.to_bits(),
        rect.y.to_bits(),
        rect.width.to_bits(),
        rect.height.to_bits(),
    ]
}

fn prepared_text_key(text: &SceneText, width: u32, height: u32, scale: f32) -> PreparedTextKey {
    let raster_scale = scale * text_transform_scale(text.transform);
    let font_size = text.font_size.max(1.0) * raster_scale;
    let wrap_width = if text.wrap_mode != 0 && text.bounds.width > 0.0 {
        (text.bounds.width * raster_scale).to_bits()
    } else {
        0
    };
    PreparedTextKey {
        text: text.text.clone(),
        font_size: font_size.to_bits(),
        family: text.font_family.clone(),
        bold: text.bold,
        italic: text.italic,
        wrap_width,
        horizontal_alignment: text.horizontal_alignment,
        vertical_alignment: text.vertical_alignment,
        bounds: rect_bits(text.bounds),
        color: color_bits(text.color),
        spans: text
            .color_spans
            .iter()
            .map(|span| (span.start, span.end, color_bits(span.color)))
            .collect(),
        opacity: text.opacity.to_bits(),
        transform: text.transform.m.map(f32::to_bits),
        clip: text.clip.map(rect_bits),
        cursor: text.cursor,
        selection: text.selection,
        selection_color: color_bits(text.selection_color),
        carets: text
            .carets
            .iter()
            .map(|caret| {
                (
                    caret.index,
                    caret.x.to_bits(),
                    caret.y.to_bits(),
                    caret.line_height.to_bits(),
                )
            })
            .collect(),
        width,
        height,
        scale: scale.to_bits(),
    }
}

struct PreparedTextLayout<'a> {
    key: TextShapeKey,
    buffer: Buffer,
    left: f32,
    top: f32,
    raster_scale: f32,
    transform: crate::scene::Transform2D,
    text: &'a SceneText,
    source_index: usize,
}

enum DrawCommand {
    Rects { start: usize, count: usize },
    Image(usize),
    Shader(usize),
    Text { first: usize, count: usize },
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
    kind: RasterKind,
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
    glyph_rasterizer: GlyphRasterizer,
    glyph_atlas: GlyphAtlas,
    text_pipeline: wgpu::RenderPipeline,
    text_pipeline_subpixel: Option<wgpu::RenderPipeline>,
    text_vertex_buffer: wgpu::Buffer,
    text_vertex_capacity: usize,
    text_cache: HashMap<TextShapeKey, Buffer>,
    prepared_text_signature: Option<u64>,
    prepared_text_ranges: Vec<(usize, usize)>,
    prepared_text_vertex_cache: HashMap<PreparedTextKey, Rc<Vec<TextVertex>>>,
    image_texture_cache: Vec<(
        Rc<ImageData>,
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::BindGroup,
    )>,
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
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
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
        rasterizer: &mut GlyphRasterizer,
        key: CacheKey,
    ) -> Option<AtlasGlyph> {
        if let Some(glyph) = self.glyphs.get(&key) {
            return Some(*glyph);
        }
        let image = rasterizer.rasterize(font_system, key)?;
        let width = image.width;
        let height = image.height;
        let kind = image.kind;
        if width == 0 || height == 0 {
            let glyph = AtlasGlyph {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                left: image.left,
                top: image.top,
                kind,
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
            left: image.left,
            top: image.top,
            kind,
        };

        let pixel_count = (width * height) as usize;
        let mut pixels = vec![0u8; pixel_count * 4];
        match kind {
            RasterKind::Color => {
                let copy = image.data.len().min(pixels.len());
                pixels[..copy].copy_from_slice(&image.data[..copy]);
                // The atlas is linear; color bitmaps arrive in sRGB.
                for pixel in pixels.chunks_exact_mut(4) {
                    pixel[0] = srgb_to_linear_u8(pixel[0]);
                    pixel[1] = srgb_to_linear_u8(pixel[1]);
                    pixel[2] = srgb_to_linear_u8(pixel[2]);
                }
            }
            RasterKind::SubpixelMask => {
                let copy = image.data.len().min(pixels.len());
                pixels[..copy].copy_from_slice(&image.data[..copy]);
                for pixel in pixels.chunks_exact_mut(4) {
                    pixel[3] = 255;
                }
            }
            RasterKind::Mask => {
                let channels = (image.data.len() / pixel_count.max(1)).max(1);
                for index in 0..pixel_count {
                    let alpha = image.data.get(index * channels).copied().unwrap_or(0);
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

fn create_text_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    attributes: &[wgpu::VertexAttribute],
    format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: size_of::<TextVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes,
            }],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    })
}

fn srgb_to_linear_u8(value: u8) -> u8 {
    let value = value as f32 / 255.0;
    let linear = if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    };
    (linear.clamp(0.0, 1.0) * 255.0).round() as u8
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
        format: wgpu::TextureFormat::Rgba8Unorm,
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
            6 => Float32x4,
            7 => Float32x2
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

        let font_system = crate::font::new_font_system();
        let subpixel_supported = device
            .features()
            .contains(wgpu::Features::DUAL_SOURCE_BLENDING);
        let glyph_rasterizer =
            GlyphRasterizer::new(crate::font::system_raster_settings(), subpixel_supported);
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
        let text_pipeline = create_text_pipeline(
            device,
            &text_pipeline_layout,
            &text_shader,
            &text_attributes,
            format,
            wgpu::BlendState::ALPHA_BLENDING,
            "qmlrs text pipeline",
        );
        let text_pipeline_subpixel = if glyph_rasterizer.uses_subpixel() {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("qmlrs subpixel text shader"),
                source: wgpu::ShaderSource::Wgsl(TEXT_SHADER_SUBPIXEL.into()),
            });
            let blend = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Src1,
                    dst_factor: wgpu::BlendFactor::OneMinusSrc1,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Src1,
                    dst_factor: wgpu::BlendFactor::OneMinusSrc1,
                    operation: wgpu::BlendOperation::Add,
                },
            };
            Some(create_text_pipeline(
                device,
                &text_pipeline_layout,
                &shader,
                &text_attributes,
                format,
                blend,
                "qmlrs subpixel text pipeline",
            ))
        } else {
            None
        };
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
            glyph_rasterizer,
            glyph_atlas,
            text_pipeline,
            text_pipeline_subpixel,
            text_vertex_buffer,
            text_vertex_capacity,
            text_cache: HashMap::new(),
            prepared_text_signature: None,
            prepared_text_ranges: Vec::new(),
            prepared_text_vertex_cache: HashMap::new(),
            image_texture_cache: Vec::new(),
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
        self.render_scaled(device, queue, view, width, height, scene, 1.0)
    }

    /// Renders a scene whose coordinates are logical QML pixels into a
    /// physical pixel target.  `scale_factor` is the display's device pixel
    /// ratio; text is shaped at the physical size so it stays crisp.
    #[allow(clippy::too_many_arguments)]
    pub fn render_scaled(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        scene: &Scene,
        scale_factor: f32,
    ) -> Result<()> {
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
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
        let mut text_items = Vec::new();
        let mut commands = Vec::new();
        let mut text_hasher = DefaultHasher::new();
        width.hash(&mut text_hasher);
        height.hash(&mut text_hasher);
        scale.to_bits().hash(&mut text_hasher);

        let item_order = batch_scene_items(&scene.items);
        for &item_index in &item_order {
            let item = &scene.items[item_index];
            match item {
                SceneItem::Rect {
                    bounds,
                    color,
                    radius,
                    border_width,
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
                        rect: bounds_array(scaled_rect(*bounds, scale)),
                        color,
                        params: [*radius * scale, *opacity, 0.0, gradient_enabled],
                        clip: [0.0; 4],
                        transform: [
                            transform.m[0],
                            transform.m[1],
                            transform.m[2],
                            transform.m[3],
                        ],
                        translation: [
                            transform.m[4] * scale,
                            transform.m[5] * scale,
                            gradient_row,
                            if horizontal { 1.0 } else { 0.0 },
                        ],
                        border: [*border_width * scale, 0.0],
                    });
                    if let Some(clip) = clip {
                        if let Some(last) = rect_instances.last_mut() {
                            last.params[2] = 1.0;
                            last.clip = clip_array(scaled_rect(*clip, scale));
                        }
                    }
                    if let Some(DrawCommand::Rects { count, .. }) = commands.last_mut() {
                        *count += 1;
                    } else {
                        commands.push(DrawCommand::Rects {
                            start: rect_instances.len() - 1,
                            count: 1,
                        });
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
                        scaled_rect(*bounds, scale),
                        *fill_mode,
                        image,
                        clip.map(|clip| scaled_rect(clip, scale)),
                        *opacity,
                        scaled_transform(*transform, scale),
                    );
                    let bind_group = self.image_bind_group(device, queue, image);
                    image_batches.push((start, image_vertices.len() - start, bind_group));
                    commands.push(DrawCommand::Image(image_batches.len() - 1));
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
                        scaled_rect(*bounds, scale),
                        scaled_transform(*transform, scale),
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
                    commands.push(DrawCommand::Shader(shader_batches.len() - 1));
                }
                SceneItem::Text { text, .. } => {
                    hash_scene_text(text, &mut text_hasher);
                    let index = text_items.len();
                    text_items.push(text);
                    if let Some(DrawCommand::Text { count, .. }) = commands.last_mut() {
                        *count += 1;
                    } else {
                        commands.push(DrawCommand::Text {
                            first: index,
                            count: 1,
                        });
                    }
                }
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

        let text_signature = text_hasher.finish();
        let text_ranges = if self.prepared_text_signature == Some(text_signature) {
            self.prepared_text_ranges.clone()
        } else {
            let (_, ranges) = self.prepare_text(device, queue, text_items, width, height, scale)?;
            self.prepared_text_signature = Some(text_signature);
            self.prepared_text_ranges = ranges.clone();
            ranges
        };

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

            for command in &commands {
                match command {
                    DrawCommand::Rects { start, count } => {
                        if *count == 0 {
                            continue;
                        }
                        pass.set_pipeline(&self.rect_pipeline);
                        pass.set_bind_group(0, &self.uniform_bind_group, &[]);
                        pass.set_bind_group(1, &self.gradient_bind_group, &[]);
                        pass.set_vertex_buffer(0, self.quad_buffer.slice(..));
                        pass.set_vertex_buffer(1, self.rect_instance_buffer.slice(..));
                        pass.draw(0..6, *start as u32..(*start + *count) as u32);
                    }
                    DrawCommand::Image(index) => {
                        let (start, count, bind_group) = &image_batches[*index];
                        pass.set_pipeline(&self.image_pipeline);
                        pass.set_bind_group(0, &self.uniform_bind_group, &[]);
                        pass.set_vertex_buffer(0, self.image_vertex_buffer.slice(..));
                        pass.set_bind_group(1, bind_group, &[]);
                        pass.draw(*start as u32..(*start + *count) as u32, 0..1);
                    }
                    DrawCommand::Shader(index) => {
                        let (start, count, hash, _) = &shader_batches[*index];
                        pass.set_bind_group(0, &self.shader_bind_group, &[]);
                        pass.set_vertex_buffer(0, self.shader_vertex_buffer.slice(..));
                        if let Some(pipeline) = self.shader_pipelines.get(hash) {
                            pass.set_pipeline(pipeline);
                            pass.draw(*start as u32..(*start + *count) as u32, 0..1);
                        }
                    }
                    DrawCommand::Text { first, count } => {
                        let mut start = None;
                        let mut end = 0usize;
                        for &(range_start, range_count) in
                            text_ranges.iter().skip(*first).take(*count)
                        {
                            if range_count > 0 {
                                start.get_or_insert(range_start);
                                end = range_start + range_count;
                            }
                        }
                        let Some(start) = start else {
                            continue;
                        };
                        if start >= end {
                            continue;
                        }
                        if let Some(pipeline) = &self.text_pipeline_subpixel {
                            pass.set_pipeline(pipeline);
                        } else {
                            pass.set_pipeline(&self.text_pipeline);
                        }
                        pass.set_bind_group(0, &self.uniform_bind_group, &[]);
                        pass.set_bind_group(1, &self.glyph_atlas.bind_group, &[]);
                        pass.set_vertex_buffer(0, self.text_vertex_buffer.slice(..));
                        pass.draw(start as u32..end as u32, 0..1);
                    }
                }
            }
        }
        queue.submit(Some(encoder.finish()));
        Ok(())
    }

    fn image_bind_group(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image: &Rc<ImageData>,
    ) -> wgpu::BindGroup {
        if let Some((_, _, _, bind_group)) = self
            .image_texture_cache
            .iter()
            .find(|(cached, _, _, _)| Rc::ptr_eq(cached, image))
        {
            return bind_group.clone();
        }
        let (texture, view) = create_image_texture(device, queue, image);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("qmlrs image bind group"),
            layout: &self.image_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.image_sampler),
                },
            ],
        });
        if self.image_texture_cache.len() >= 8 {
            self.image_texture_cache.remove(0);
        }
        self.image_texture_cache
            .push((image.clone(), texture, view, bind_group.clone()));
        bind_group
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
        scale: f32,
    ) -> Result<(usize, Vec<(usize, usize)>)> {
        let text_count = text_items.len();
        let page_clip = Rect::new(0.0, 0.0, width as f32, height as f32);

        loop {
            let mut cache = std::mem::take(&mut self.text_cache);
            let mut layouts = Vec::new();
            let mut keys = Vec::new();
            let mut blocks: Vec<Option<Rc<Vec<TextVertex>>>> = vec![None; text_count];

            for source_index in 0..text_count {
                let text = text_items[source_index];
                if text.text.is_empty() && text.cursor.is_none() {
                    continue;
                }
                let prepared_key = prepared_text_key(text, width, height, scale);
                if let Some(block) = self.prepared_text_vertex_cache.get(&prepared_key).cloned() {
                    blocks[source_index] = Some(block);
                    continue;
                }
                let transform_scale = text_transform_scale(text.transform);
                let raster_scale = scale * transform_scale;
                let font_size = text.font_size.max(1.0) * raster_scale;
                let line_height = (font_size * 1.25).max(1.0);
                let wrap_width = if text.wrap_mode != 0 && text.bounds.width > 0.0 {
                    Some(text.bounds.width * raster_scale)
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
                        if text.font_family == "monospace" {
                            Shaping::Basic
                        } else {
                            Shaping::Advanced
                        },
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
                        2 => (text.bounds.width * raster_scale - text_width).max(0.0),
                        4 => ((text.bounds.width * raster_scale - text_width) / 2.0).max(0.0),
                        _ => 0.0,
                    }
                } else {
                    0.0
                };
                let vertical_shift = if text.vertical_alignment & 0x40 != 0 {
                    (text.bounds.height * raster_scale - text_height).max(0.0)
                } else if text.vertical_alignment & 0x80 != 0 {
                    ((text.bounds.height * raster_scale - text_height) / 2.0).max(0.0)
                } else {
                    0.0
                };
                layouts.push(PreparedTextLayout {
                    key,
                    buffer,
                    // Shifts are already measured in physical pixels.
                    left: text.bounds.x * raster_scale + horizontal_shift,
                    top: text.bounds.y * raster_scale + vertical_shift,
                    raster_scale,
                    transform: text_quad_transform(text.transform, scale, transform_scale),
                    text,
                    source_index,
                });
                keys.push(prepared_key);
            }

            let mut built = Vec::with_capacity(layouts.len());
            let mut needs_grow = false;
            for layout in &layouts {
                match self.build_text_item_vertices(layout, page_clip, queue, scale) {
                    Some(block) => built.push(block),
                    None => {
                        needs_grow = true;
                        break;
                    }
                }
            }
            if needs_grow {
                self.text_cache = cache;
                if self.glyph_atlas.grow(device) {
                    self.prepared_text_vertex_cache.clear();
                    continue;
                }
                return Ok((0, vec![(0, 0); text_count]));
            }
            for ((layout, key), block) in layouts.into_iter().zip(keys).zip(built) {
                let block = Rc::new(block);
                if self.prepared_text_vertex_cache.len() >= 512 {
                    self.prepared_text_vertex_cache.clear();
                }
                self.prepared_text_vertex_cache.insert(key, block.clone());
                if cache.len() >= 512 {
                    cache.clear();
                }
                cache.insert(layout.key, layout.buffer);
                blocks[layout.source_index] = Some(block);
            }
            self.text_cache = cache;

            // Assemble vertices in scene paint order so merged draw commands
            // always reference monotonically increasing vertex ranges.
            let mut vertices = Vec::new();
            let mut ranges = vec![(0usize, 0usize); text_count];
            for (source_index, block) in blocks.into_iter().enumerate() {
                if let Some(block) = block {
                    let start = vertices.len();
                    vertices.extend_from_slice(&block);
                    ranges[source_index] = (start, block.len());
                }
            }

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
            return Ok((vertices.len(), ranges));
        }
    }

    fn build_text_item_vertices(
        &mut self,
        layout: &PreparedTextLayout<'_>,
        page_clip: Rect,
        queue: &wgpu::Queue,
        scale: f32,
    ) -> Option<Vec<TextVertex>> {
        let mut vertices = Vec::new();
        let text = layout.text;
        let clip = text
            .clip
            .map(|clip| scaled_rect(clip, scale))
            .unwrap_or(page_clip);
        let clip_array = [clip.x, clip.y, clip.right(), clip.bottom()];
        let transform = layout.transform;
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
                let mut last_byte = 0usize;
                let mut last_char = 0usize;
                for glyph in run.glyphs {
                    let start = glyph.start.min(run.text.len());
                    let end = glyph.end.min(run.text.len());
                    let (glyph_start, glyph_end) = if start >= last_byte && end >= start {
                        last_char += run.text[last_byte..start].chars().count();
                        let start_char = last_char;
                        let end_char = start_char + run.text[start..end].chars().count();
                        last_byte = end;
                        last_char = end_char;
                        (line_start + start_char, line_start + end_char)
                    } else {
                        (
                            line_start + run.text[..start].chars().count(),
                            line_start + run.text[..end].chars().count(),
                        )
                    };
                    if glyph_start < selection_end && glyph_end > selection_start {
                        push_text_quad(
                            transform,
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

        let mut span_index = 0usize;
        let mut last_glyph_char = 0usize;
        for run in layout.buffer.layout_runs() {
            let line_start = line_starts.get(run.line_i).copied().unwrap_or(0);
            let mut last_byte = 0usize;
            let mut last_char = 0usize;
            for glyph in run.glyphs {
                let physical = glyph.physical((layout.left, layout.top), 1.0);
                let start = glyph.start.min(run.text.len());
                let line_char = if start >= last_byte {
                    last_char += run.text[last_byte..start].chars().count();
                    last_byte = start;
                    last_char
                } else {
                    run.text[..start].chars().count()
                };
                let glyph_char = line_start + line_char;
                if glyph_char < last_glyph_char {
                    span_index = 0;
                }
                last_glyph_char = glyph_char;
                while let Some(span) = text.color_spans.get(span_index) {
                    if span.end <= glyph_char {
                        span_index += 1;
                    } else {
                        break;
                    }
                }
                let style_color = match text.color_spans.get(span_index) {
                    Some(span) if span.start <= glyph_char => span.color,
                    _ => text.color,
                };
                let [r, g, b, a] = style_color.to_linear();
                let color = [r, g, b, a * text.opacity];
                let atlas = self.glyph_atlas.ensure_glyph(
                    queue,
                    &mut self.font_system,
                    &mut self.glyph_rasterizer,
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
                let [[u0, v0], [u1, v1]] = glyph_uv(&atlas, size);
                let mode = match atlas.kind {
                    RasterKind::Mask => 0.0,
                    RasterKind::Color => 1.0,
                    RasterKind::SubpixelMask => 3.0,
                };
                push_text_quad(
                    transform,
                    TextQuad {
                        rect: [x0, y0, x1, y1],
                        uv: [[u0, v0], [u1, v0], [u0, v1], [u1, v1]],
                        color,
                        clip: clip_array,
                        mode,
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
                    transform,
                    TextQuad {
                        rect: [
                            (text.bounds.x + caret.x) * layout.raster_scale,
                            (text.bounds.y + caret.y) * layout.raster_scale,
                            (text.bounds.x + caret.x + 1.2) * layout.raster_scale,
                            (text.bounds.y + caret.y + caret.line_height) * layout.raster_scale,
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

fn glyph_uv(atlas: &AtlasGlyph, size: f32) -> [[f32; 2]; 2] {
    [
        [atlas.x as f32 / size, atlas.y as f32 / size],
        [
            (atlas.x + atlas.width) as f32 / size,
            (atlas.y + atlas.height) as f32 / size,
        ],
    ]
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

fn scaled_rect(rect: Rect, scale: f32) -> Rect {
    Rect::new(
        rect.x * scale,
        rect.y * scale,
        rect.width * scale,
        rect.height * scale,
    )
}

fn scaled_transform(transform: crate::scene::Transform2D, scale: f32) -> crate::scene::Transform2D {
    crate::scene::Transform2D {
        m: [
            transform.m[0],
            transform.m[1],
            transform.m[2],
            transform.m[3],
            transform.m[4] * scale,
            transform.m[5] * scale,
        ],
    }
}

fn text_transform_scale(transform: crate::scene::Transform2D) -> f32 {
    let scale_x = (transform.m[0] * transform.m[0] + transform.m[1] * transform.m[1]).sqrt();
    let scale_y = (transform.m[2] * transform.m[2] + transform.m[3] * transform.m[3]).sqrt();
    let scale = scale_x.max(scale_y);
    if scale.is_finite() && scale > 1e-4 {
        scale.clamp(0.25, 8.0)
    } else {
        1.0
    }
}

fn text_quad_transform(
    transform: crate::scene::Transform2D,
    scale: f32,
    transform_scale: f32,
) -> crate::scene::Transform2D {
    let inverse = 1.0 / transform_scale;
    crate::scene::Transform2D {
        m: [
            transform.m[0] * inverse,
            transform.m[1] * inverse,
            transform.m[2] * inverse,
            transform.m[3] * inverse,
            transform.m[4] * scale,
            transform.m[5] * scale,
        ],
    }
}

fn bounds_array(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn clip_array(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn batch_kind(item: &SceneItem) -> Option<u8> {
    match item {
        SceneItem::Rect { .. } => Some(0),
        SceneItem::Text { .. } => Some(1),
        _ => None,
    }
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.width > 0.0
        && a.height > 0.0
        && b.width > 0.0
        && b.height > 0.0
        && a.x < b.right()
        && b.x < a.right()
        && a.y < b.bottom()
        && b.y < a.bottom()
}

/// Group consecutive-like primitives when moving them cannot change visuals.
///
/// Scene items are painted back-to-front.  A later item may be moved before
/// intervening items as long as their axis-aligned bounds do not intersect, so
/// draw commands can be batched without changing overlap order.
fn batch_scene_items(items: &[SceneItem]) -> Vec<usize> {
    let bounds: Vec<Rect> = items.iter().map(SceneItem::bounds).collect();
    let mut order = Vec::with_capacity(items.len());
    for index in 0..items.len() {
        let Some(kind) = batch_kind(&items[index]) else {
            order.push(index);
            continue;
        };
        let last_same = order
            .iter()
            .rposition(|&item| batch_kind(&items[item]) == Some(kind));
        match last_same {
            Some(position) if position + 1 == order.len() => order.push(index),
            Some(position) => {
                let current = bounds[index];
                let conflicts = order[position + 1..]
                    .iter()
                    .any(|&other| rects_overlap(current, bounds[other]));
                if conflicts {
                    order.push(index);
                } else {
                    order.insert(position + 1, index);
                }
            }
            None => order.push(index),
        }
    }
    order
}

fn hash_color(hasher: &mut impl Hasher, color: crate::value::Color) {
    color.r.to_bits().hash(hasher);
    color.g.to_bits().hash(hasher);
    color.b.to_bits().hash(hasher);
    color.a.to_bits().hash(hasher);
}

fn hash_rect(hasher: &mut impl Hasher, rect: Rect) {
    rect.x.to_bits().hash(hasher);
    rect.y.to_bits().hash(hasher);
    rect.width.to_bits().hash(hasher);
    rect.height.to_bits().hash(hasher);
}

fn hash_scene_text(text: &SceneText, hasher: &mut DefaultHasher) {
    text.text.hash(hasher);
    hash_rect(hasher, text.bounds);
    hash_color(hasher, text.color);
    text.color_spans.len().hash(hasher);
    for span in &text.color_spans {
        span.start.hash(hasher);
        span.end.hash(hasher);
        hash_color(hasher, span.color);
    }
    text.font_size.to_bits().hash(hasher);
    text.font_family.hash(hasher);
    text.bold.hash(hasher);
    text.italic.hash(hasher);
    text.horizontal_alignment.hash(hasher);
    text.vertical_alignment.hash(hasher);
    text.wrap_mode.hash(hasher);
    if let Some(clip) = text.clip {
        hash_rect(hasher, clip);
    }
    text.opacity.to_bits().hash(hasher);
    for value in text.transform.m {
        value.to_bits().hash(hasher);
    }
    text.carets.len().hash(hasher);
    for caret in &text.carets {
        caret.index.hash(hasher);
        caret.x.to_bits().hash(hasher);
        caret.y.to_bits().hash(hasher);
        caret.line_height.to_bits().hash(hasher);
    }
    text.cursor.hash(hasher);
    text.selection.hash(hasher);
    hash_color(hasher, text.selection_color);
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
        let required_features = if adapter
            .features()
            .contains(wgpu::Features::DUAL_SOURCE_BLENDING)
        {
            wgpu::Features::DUAL_SOURCE_BLENDING
        } else {
            wgpu::Features::empty()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("qmlrs headless device"),
            required_features,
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
            .map(|_| ())
            .map_err(|error| Error::Renderer(error.to_string()))
    }

    pub fn render(&mut self, scene: &Scene) -> Result<Vec<u8>> {
        self.render_scaled(scene, 1.0)
    }

    /// Renders a logical-coordinate scene into this physical-size target.
    pub fn render_scaled(&mut self, scene: &Scene, scale_factor: f32) -> Result<Vec<u8>> {
        self.renderer.render_scaled(
            &self.device,
            &self.queue,
            &self.view,
            self.width,
            self.height,
            scene,
            scale_factor,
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

    /// Renders a frame and encodes it as PNG.
    #[cfg(feature = "images")]
    pub fn render_png(&mut self, scene: &Scene) -> Result<Vec<u8>> {
        self.render_png_scaled(scene, 1.0)
    }

    /// Renders a logical-coordinate scene at `scale_factor` and encodes it as
    /// PNG.
    #[cfg(feature = "images")]
    pub fn render_png_scaled(&mut self, scene: &Scene, scale_factor: f32) -> Result<Vec<u8>> {
        let pixels = self.render_scaled(scene, scale_factor)?;
        let mut output = Vec::new();
        image::codecs::png::PngEncoder::new(&mut output)
            .write_image(
                &pixels,
                self.width.max(1),
                self.height.max(1),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|error| Error::Renderer(error.to_string()))?;
        Ok(output)
    }
}

fn align_to(value: u32, alignment: u32) -> u32 {
    value.div_ceil(alignment) * alignment
}

// Keep these types referenced for documentation and feature-gated builds.
#[allow(dead_code)]
fn _unused(_: HashMap<u8, u8>, _: wgpu::Extent3d) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_atlas_uvs_map_texel_edges() {
        let atlas = AtlasGlyph {
            x: 4,
            y: 6,
            width: 3,
            height: 2,
            left: 0,
            top: 0,
            kind: RasterKind::Mask,
        };
        let [[u0, v0], [u1, v1]] = glyph_uv(&atlas, 16.0);
        assert_eq!((u0 * 16.0, v0 * 16.0), (4.0, 6.0));
        assert_eq!((u1 * 16.0, v1 * 16.0), (7.0, 8.0));
    }

    #[test]
    fn text_transform_scale_and_quad_transform_preserve_placement() {
        let transform = crate::scene::Transform2D {
            m: [0.0, 2.0, -2.0, 0.0, 5.0, 7.0],
        };
        let transform_scale = text_transform_scale(transform);
        assert!((transform_scale - 2.0).abs() < 1e-5);
        let render_scale = 1.5;
        let adjusted = text_quad_transform(transform, render_scale, transform_scale);
        let p = (10.0, 20.0);
        let (px, py) = (p.0 * render_scale, p.1 * render_scale);
        let expected = (
            transform.m[0] * px + transform.m[2] * py + transform.m[4] * render_scale,
            transform.m[1] * px + transform.m[3] * py + transform.m[5] * render_scale,
        );
        let actual = adjusted.apply(
            p.0 * render_scale * transform_scale,
            p.1 * render_scale * transform_scale,
        );
        assert!((expected.0 - actual.0).abs() < 1e-4);
        assert!((expected.1 - actual.1).abs() < 1e-4);
    }
}
