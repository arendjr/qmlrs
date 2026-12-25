//! Scene graph generation and QtQuick-compatible item layout.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use cosmic_text::{Align, Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, Weight};

use crate::model::model_from_value;
use crate::object::{FastHasher, ObjectData, QmlObject};

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;
type FastSet<T> = HashSet<T, BuildHasherDefault<FastHasher>>;
use crate::richtext;
use crate::value::{Color, Value};

pub use crate::richtext::TextColorSpan;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform2D {
    /// Affine matrix in the form `[a, b, c, d, e, f]`.
    pub m: [f32; 6],
}

impl Default for Transform2D {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform2D {
    pub const IDENTITY: Self = Self {
        m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };

    pub const fn translation(x: f32, y: f32) -> Self {
        Self {
            m: [1.0, 0.0, 0.0, 1.0, x, y],
        }
    }

    pub fn scale(x: f32, y: f32) -> Self {
        Self {
            m: [x, 0.0, 0.0, y, 0.0, 0.0],
        }
    }

    pub fn rotation(degrees: f32) -> Self {
        let radians = degrees.to_radians();
        let (sin, cos) = radians.sin_cos();
        Self {
            m: [cos, sin, -sin, cos, 0.0, 0.0],
        }
    }

    pub fn then(self, other: Self) -> Self {
        let [a0, b0, c0, d0, e0, f0] = self.m;
        let [a1, b1, c1, d1, e1, f1] = other.m;
        Self {
            m: [
                a1 * a0 + c1 * b0,
                b1 * a0 + d1 * b0,
                a1 * c0 + c1 * d0,
                b1 * c0 + d1 * d0,
                a1 * e0 + c1 * f0 + e1,
                b1 * e0 + d1 * f0 + f1,
            ],
        }
    }

    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.m;
        (a * x + c * y + e, b * x + d * y + f)
    }

    pub fn inverse(self) -> Self {
        let [a, b, c, d, e, f] = self.m;
        let determinant = a * d - b * c;
        if determinant.abs() < f32::EPSILON {
            return Self::IDENTITY;
        }
        let inv = 1.0 / determinant;
        Self {
            m: [
                d * inv,
                -b * inv,
                -c * inv,
                a * inv,
                (c * f - d * e) * inv,
                (b * e - a * f) * inv,
            ],
        }
    }

    pub fn is_identity(self) -> bool {
        self == Self::IDENTITY
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.width / 2.0
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.height / 2.0
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn intersect(&self, other: Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GradientStopData {
    pub position: f32,
    pub color: Color,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GradientData {
    pub stops: Vec<GradientStopData>,
    pub horizontal: bool,
}

#[derive(Debug, Clone)]
pub struct ImageData {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextCaret {
    /// Character index in the text.
    pub index: usize,
    /// Caret x offset from the text layout origin.
    pub x: f32,
    /// Top of the caret line.
    pub y: f32,
    pub line_height: f32,
}

struct CaretLayout<'a> {
    text: &'a str,
    font_size: f32,
    family: &'a str,
    bold: bool,
    italic: bool,
    wrap_width: Option<f32>,
    alignment: i32,
}

#[derive(Debug, Clone)]
pub struct SceneText {
    pub bounds: Rect,
    pub text: String,
    pub color: Color,
    /// Per-character colour spans from rich text, in character indices.
    pub color_spans: Vec<TextColorSpan>,
    pub font_size: f32,
    pub font_family: String,
    pub bold: bool,
    pub italic: bool,
    pub horizontal_alignment: i32,
    pub vertical_alignment: i32,
    pub wrap_mode: i32,
    pub clip: Option<Rect>,
    pub opacity: f32,
    pub transform: Transform2D,
    pub carets: Vec<TextCaret>,
    pub cursor: Option<usize>,
    pub selection: Option<(usize, usize)>,
    pub selection_color: Color,
    /// Character offset of `text` within the full document, used to map visible
    /// carets back to document positions for virtualized editors.
    pub char_offset: usize,
}

impl SceneText {
    pub fn color_at(&self, index: usize) -> Option<Color> {
        let position = self.color_spans.partition_point(|span| span.end <= index);
        let span = self.color_spans.get(position)?;
        (span.start <= index).then_some(span.color)
    }
}

#[derive(Debug, Clone)]
pub enum SceneItem {
    Rect {
        node_id: u64,
        bounds: Rect,
        color: Color,
        gradient: Option<GradientData>,
        radius: f32,
        border_width: f32,
        clip: Option<Rect>,
        opacity: f32,
        transform: Transform2D,
    },
    Image {
        node_id: u64,
        bounds: Rect,
        image: Rc<ImageData>,
        fill_mode: i32,
        clip: Option<Rect>,
        opacity: f32,
        transform: Transform2D,
    },
    Text {
        node_id: u64,
        text: SceneText,
    },
    ShaderEffect {
        node_id: u64,
        bounds: Rect,
        fragment_shader: String,
        color: Color,
        clip: Option<Rect>,
        opacity: f32,
        transform: Transform2D,
    },
}

impl SceneItem {
    pub fn node_id(&self) -> u64 {
        match self {
            SceneItem::Rect { node_id, .. }
            | SceneItem::Image { node_id, .. }
            | SceneItem::Text { node_id, .. }
            | SceneItem::ShaderEffect { node_id, .. } => *node_id,
        }
    }

    /// Axis-aligned bounds in scene coordinates, including the item transform.
    pub fn bounds(&self) -> Rect {
        match self {
            SceneItem::Rect {
                bounds, transform, ..
            }
            | SceneItem::Image {
                bounds, transform, ..
            }
            | SceneItem::ShaderEffect {
                bounds, transform, ..
            } => transformed_bounds(*bounds, *transform),
            SceneItem::Text { text, .. } => transformed_bounds(text.bounds, text.transform),
        }
    }
}

fn transformed_bounds(bounds: Rect, transform: Transform2D) -> Rect {
    let corners = [
        transform.apply(bounds.x, bounds.y),
        transform.apply(bounds.right(), bounds.y),
        transform.apply(bounds.x, bounds.bottom()),
        transform.apply(bounds.right(), bounds.bottom()),
    ];
    let min_x = corners
        .iter()
        .map(|(x, _)| *x)
        .fold(f32::INFINITY, f32::min);
    let min_y = corners
        .iter()
        .map(|(_, y)| *y)
        .fold(f32::INFINITY, f32::min);
    let max_x = corners
        .iter()
        .map(|(x, _)| *x)
        .fold(f32::NEG_INFINITY, f32::max);
    let max_y = corners
        .iter()
        .map(|(_, y)| *y)
        .fold(f32::NEG_INFINITY, f32::max);
    Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    MouseArea,
    TextInput,
    ListView,
    Flickable,
    WebView,
}

#[derive(Debug, Clone)]
pub struct InputArea {
    pub node_id: u64,
    pub bounds: Rect,
    pub clip: Option<Rect>,
    pub kind: InputKind,
    pub transform: Transform2D,
    /// Effective content extent for scrollable containers.  Flickables derive
    /// this from their children when `contentWidth`/`contentHeight` are not
    /// explicitly set, mirroring Qt's content item sizing.
    pub content_width: f32,
    pub content_height: f32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct AnchorGeometry {
    pub node_id: u64,
    pub width: f32,
    pub height: f32,
    pub constrain_width: bool,
    pub constrain_height: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub background: Color,
    pub items: Vec<SceneItem>,
    pub input_areas: Vec<InputArea>,
    /// Implicit sizes measured for positioners (Row/Column/Grid).  The engine
    /// mirrors these into the QML `implicitWidth`/`implicitHeight` properties
    /// so bindings such as `contentHeight: column.implicitHeight` behave like
    /// they do in Qt.
    pub implicit_sizes: HashMap<u64, (f32, f32)>,
    /// Content extents measured for scrollable views (Flickable/ListView).  The
    /// engine mirrors ListView extents into `contentWidth`/`contentHeight`.
    pub view_content_sizes: HashMap<u64, (f32, f32)>,
    pub(crate) anchor_geometry: Vec<AnchorGeometry>,
}

impl Scene {
    pub fn hit_test(&self, x: f32, y: f32) -> Option<&InputArea> {
        self.input_areas.iter().rev().find(|area| {
            let (local_x, local_y) = area.transform.inverse().apply(x, y);
            area.bounds.contains(local_x, local_y)
                && area.clip.map(|clip| clip.contains(x, y)).unwrap_or(true)
        })
    }

    /// Caret positions for a text input/editor, in its local (untransformed)
    /// coordinate space relative to the item rectangle.
    pub fn text_carets(&self, node_id: u64) -> Option<&[TextCaret]> {
        self.text_caret_layout(node_id).map(|(carets, _, _)| carets)
    }

    /// Caret layout together with the visible text rectangle and the character
    /// offset of that visible slice inside the document.
    pub fn text_caret_layout(&self, node_id: u64) -> Option<(&[TextCaret], Rect, usize)> {
        self.items.iter().find_map(|item| match item {
            SceneItem::Text { node_id: id, text } if *id == node_id && !text.carets.is_empty() => {
                Some((text.carets.as_slice(), text.bounds, text.char_offset))
            }
            _ => None,
        })
    }

    pub fn input_at(&self, x: f32, y: f32, kind: InputKind) -> Option<&InputArea> {
        self.input_areas.iter().rev().find(|area| {
            let (local_x, local_y) = area.transform.inverse().apply(x, y);
            area.kind == kind
                && area.bounds.contains(local_x, local_y)
                && area.clip.map(|clip| clip.contains(x, y)).unwrap_or(true)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TextMeasureKey {
    text: String,
    font_size: u32,
    family: String,
    bold: bool,
    italic: bool,
    wrap_width: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TextCaretKey {
    text: String,
    font_size: u32,
    family: String,
    bold: bool,
    italic: bool,
    wrap_width: Option<u32>,
    alignment: i32,
}

pub(crate) type ImageCacheKey = (PathBuf, u64, Option<std::time::SystemTime>);
pub(crate) type ImageCache = HashMap<ImageCacheKey, Option<Rc<ImageData>>>;

pub(crate) struct TextMeasurer {
    font_system: FontSystem,
    cache: HashMap<TextMeasureKey, (f32, f32)>,
    carets: HashMap<TextCaretKey, Vec<TextCaret>>,
}

impl TextMeasurer {
    pub fn new() -> Self {
        Self {
            font_system: crate::font::new_font_system(),
            cache: HashMap::new(),
            carets: HashMap::new(),
        }
    }

    fn measure(
        &mut self,
        text: &str,
        font_size: f32,
        family: &str,
        bold: bool,
        italic: bool,
        wrap_width: Option<f32>,
    ) -> (f32, f32) {
        let font_size = font_size.max(1.0);
        let wrap_width = wrap_width.map(|width| width.max(0.0));
        let key = TextMeasureKey {
            text: text.to_string(),
            font_size: font_size.to_bits(),
            family: family.to_string(),
            bold,
            italic,
            wrap_width: wrap_width.map(f32::to_bits),
        };
        if let Some(measurement) = self.cache.get(&key) {
            return *measurement;
        }

        let line_height = (font_size * 1.25).max(1.0);
        let metrics = Metrics::new(font_size, line_height);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_size(&mut self.font_system, wrap_width, None);
        let shaping = if family == "monospace" {
            Shaping::Basic
        } else {
            Shaping::Advanced
        };
        let family = match family {
            "" | "sans-serif" | "Sans" => Family::SansSerif,
            "serif" => Family::Serif,
            "monospace" => Family::Monospace,
            other => Family::Name(other),
        };
        let mut attrs = Attrs::new().family(family);
        if bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if italic {
            attrs = attrs.style(Style::Italic);
        }
        buffer.set_text(&mut self.font_system, text, &attrs, shaping);
        buffer.shape_until_scroll(&mut self.font_system, false);
        let mut measured_width: f32 = 0.0;
        let mut lines = 0usize;
        for run in buffer.layout_runs() {
            measured_width = measured_width.max(run.line_w);
            lines += 1;
        }
        if lines == 0 {
            lines = 1;
        }
        let measured_height = lines as f32 * line_height;
        let measurement = (
            measured_width.ceil().max(0.0),
            measured_height.max(line_height),
        );
        if self.cache.len() >= 2048 {
            self.cache.clear();
        }
        self.cache.insert(key, measurement);
        measurement
    }

    fn caret_positions(&mut self, spec: CaretLayout<'_>) -> Vec<TextCaret> {
        let CaretLayout {
            text,
            font_size,
            family,
            bold,
            italic,
            wrap_width,
            alignment,
        } = spec;
        let font_size = font_size.max(1.0);
        let wrap_width = wrap_width.map(|width| width.max(0.0));
        let key = TextCaretKey {
            text: text.to_string(),
            font_size: font_size.to_bits(),
            family: family.to_string(),
            bold,
            italic,
            wrap_width: wrap_width.map(f32::to_bits),
            alignment,
        };
        if let Some(carets) = self.carets.get(&key) {
            return carets.clone();
        }

        let line_height = (font_size * 1.25).max(1.0);
        let metrics = Metrics::new(font_size, line_height);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_size(&mut self.font_system, wrap_width, None);
        let monospace = family == "monospace";
        let family = match family {
            "" | "sans-serif" | "Sans" => Family::SansSerif,
            "serif" => Family::Serif,
            "monospace" => Family::Monospace,
            other => Family::Name(other),
        };
        let mut attrs = Attrs::new().family(family);
        if bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if italic {
            attrs = attrs.style(Style::Italic);
        }
        let align = match alignment & 0xF {
            2 => Some(Align::Right),
            4 => Some(Align::Center),
            8 => Some(Align::Justified),
            _ => Some(Align::Left),
        };
        let shaping = if monospace {
            Shaping::Basic
        } else {
            Shaping::Advanced
        };
        buffer.set_rich_text(
            &mut self.font_system,
            [(text, attrs.clone())],
            &attrs,
            shaping,
            align,
        );
        buffer.shape_until_scroll(&mut self.font_system, false);
        let carets = layout_carets(&buffer, line_height);
        if self.carets.len() >= 512 {
            self.carets.clear();
        }
        self.carets.insert(key, carets.clone());
        carets
    }
}

pub(crate) fn build(
    root: Option<&QmlObject>,
    text_measurer: &mut TextMeasurer,
    image_cache: &mut ImageCache,
    webview_images: &HashMap<u64, Rc<ImageData>>,
    width: f32,
    height: f32,
) -> Scene {
    let mut scene = Scene {
        width,
        height,
        background: Color::WHITE,
        ..Scene::default()
    };
    let Some(root) = root else {
        return scene;
    };
    let root_type = root.type_name();
    if root_type == "Window" || root_type == "ApplicationWindow" {
        if let Value::Color(color) = root.property("color") {
            scene.background = color;
        }
    }

    let mut layout = Layout {
        map: FastMap::default(),
        stack: FastSet::default(),
        text: text_measurer,
        image_cache,
        anchor_geometry: Vec::new(),
        content_sizes: FastMap::default(),
        implicit_sizes: FastMap::default(),
    };
    let root_rect = Rect::new(0.0, 0.0, width, height);
    layout.map.insert(root.node_id(), root_rect);
    layout.layout_children(root, root_rect);

    let anchor_geometry = std::mem::take(&mut layout.anchor_geometry);
    let content_sizes = std::mem::take(&mut layout.content_sizes);
    scene.implicit_sizes = layout.implicit_sizes.drain().collect();
    scene.view_content_sizes = content_sizes
        .iter()
        .map(|(node_id, size)| (*node_id, *size))
        .collect();
    let mut painter = Painter {
        scene: &mut scene,
        map: layout.map,
        text: layout.text,
        image_cache: layout.image_cache,
        webview_images,
        content_sizes,
    };
    let clip = if bool_prop(root, "clip") {
        Some(root_rect)
    } else {
        None
    };
    painter.paint_node(root, clip, 1.0, Transform2D::IDENTITY);
    scene.anchor_geometry = anchor_geometry;
    scene
}

struct Layout<'a> {
    map: FastMap<u64, Rect>,
    stack: FastSet<u64>,
    text: &'a mut TextMeasurer,
    image_cache: &'a mut ImageCache,
    anchor_geometry: Vec<AnchorGeometry>,
    content_sizes: FastMap<u64, (f32, f32)>,
    implicit_sizes: FastMap<u64, (f32, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AnchorEdge {
    Left,
    Right,
    Top,
    Bottom,
    HorizontalCenter,
    VerticalCenter,
}

/// Decode an anchor reference produced by the JS object bridge.
fn anchor_reference(value: &Value) -> Option<(QmlObject, Option<AnchorEdge>)> {
    match value {
        Value::Object(object) => Some((object.clone(), None)),
        Value::Map(map) => {
            let target = match map.get("qmlrsAnchorTarget") {
                Some(Value::Object(object)) => object.clone(),
                _ => return None,
            };
            let edge = match map.get("qmlrsAnchorEdge").and_then(Value::as_str) {
                Some("left") => Some(AnchorEdge::Left),
                Some("right") => Some(AnchorEdge::Right),
                Some("top") => Some(AnchorEdge::Top),
                Some("bottom") => Some(AnchorEdge::Bottom),
                Some("horizontalCenter") => Some(AnchorEdge::HorizontalCenter),
                Some("verticalCenter") => Some(AnchorEdge::VerticalCenter),
                _ => None,
            };
            Some((target, edge))
        }
        _ => None,
    }
}

fn reference_x(rect: Rect, edge: Option<AnchorEdge>, default: AnchorEdge) -> f32 {
    match edge.unwrap_or(default) {
        AnchorEdge::Right => rect.right(),
        AnchorEdge::HorizontalCenter => rect.center_x(),
        _ => rect.x,
    }
}

fn reference_y(rect: Rect, edge: Option<AnchorEdge>, default: AnchorEdge) -> f32 {
    match edge.unwrap_or(default) {
        AnchorEdge::Bottom => rect.bottom(),
        AnchorEdge::VerticalCenter => rect.center_y(),
        _ => rect.y,
    }
}

impl<'a> Layout<'a> {
    fn layout_children(&mut self, node: &QmlObject, node_rect: Rect) {
        let layout = match node.data().type_name.as_str() {
            "Row" => 1,
            "Column" => 2,
            "Grid" => 3,
            "ListView" | "TreeView" => 4,
            "Flickable" => 5,
            _ => 0,
        };
        match layout {
            1 => self.layout_row(node, node_rect),
            2 => self.layout_column(node, node_rect),
            3 => self.layout_grid(node, node_rect),
            4 => self.layout_list_view(node, node_rect),
            5 => self.layout_flickable(node, node_rect),
            _ => {
                for child in visual_children(node) {
                    self.layout_object(&child, node_rect);
                }
            }
        }
    }

    fn layout_flickable(&mut self, node: &QmlObject, node_rect: Rect) {
        let content_x = number_prop(node, "contentX") as f32;
        let content_y = number_prop(node, "contentY") as f32;
        let children = visual_children(node);
        let mut extent_x: f32 = 0.0;
        let mut extent_y: f32 = 0.0;
        for child in &children {
            let child_rect = self.layout_object(child, node_rect);
            extent_x = extent_x.max(child_rect.right() - node_rect.x);
            extent_y = extent_y.max(child_rect.bottom() - node_rect.y);
        }
        let explicit_width = number_prop(node, "contentWidth") as f32;
        let explicit_height = number_prop(node, "contentHeight") as f32;
        let content_width = if explicit_width > 0.0 {
            explicit_width
        } else {
            extent_x
        };
        let content_height = if explicit_height > 0.0 {
            explicit_height
        } else {
            extent_y
        };
        self.content_sizes
            .insert(node.node_id(), (content_width, content_height));
        // The declared content position is clamped the same way a real
        // Flickable clamps interactive movement: content cannot leave a gap at
        // the top or left, nor scroll past its own extent.
        let offset_x = content_x.clamp(0.0, (content_width - node_rect.width).max(0.0));
        let offset_y = content_y.clamp(0.0, (content_height - node_rect.height).max(0.0));
        if offset_x != 0.0 || offset_y != 0.0 {
            for child in &children {
                self.shift_subtree(child, -offset_x, -offset_y);
            }
        }
    }

    fn layout_list_view(&mut self, node: &QmlObject, node_rect: Rect) {
        let content_y = number_prop(node, "contentY") as f32;
        let spacing = number_prop(node, "spacing") as f32;
        let generated: HashSet<_> = node
            .data()
            .generated_children
            .iter()
            .map(QmlObject::node_id)
            .collect();
        let mut cursor = node_rect.y - content_y;
        let mut content_height = 0.0f32;
        let mut content_width = node_rect.width;
        for child in visual_children(node) {
            if !generated.is_empty() && !generated.contains(&child.node_id()) {
                continue;
            }
            let child_rect = self.layout_object(&child, node_rect);
            let width = if child_rect.width <= 0.0 {
                node_rect.width
            } else {
                child_rect.width
            };
            let dx = node_rect.x - child_rect.x;
            let dy = cursor - child_rect.y;
            self.shift_subtree(&child, dx, dy);
            let height = self
                .map
                .get(&child.node_id())
                .map(|rect| rect.height)
                .unwrap_or(0.0);
            if width > 0.0 {
                if let Some(rect) = self.map.get_mut(&child.node_id()) {
                    rect.width = width;
                }
            }
            cursor += height + spacing;
            content_height += height + spacing;
            content_width = content_width.max(width);
        }
        let content_height = (content_height - spacing).max(0.0);
        self.content_sizes
            .insert(node.node_id(), (content_width, content_height));
    }

    fn layout_row(&mut self, node: &QmlObject, node_rect: Rect) {
        let spacing = number_prop(node, "spacing") as f32;
        let mut cursor = node_rect.x;
        let mut max_height: f32 = 0.0;
        for child in visual_children(node) {
            let rect = self.layout_object(&child, node_rect);
            let width = if rect.width > 0.0 {
                rect.width
            } else {
                self.assign_implicit_width(&child, node_rect)
            };
            let dx = cursor - rect.x;
            let dy = node_rect.y - rect.y;
            self.shift_subtree(&child, dx, dy);
            max_height = max_height.max(self.rect_of(&child).height);
            cursor += width + spacing;
        }
        let implicit_width = (cursor - node_rect.x - spacing).max(0.0);
        self.implicit_sizes
            .insert(node.node_id(), (implicit_width, max_height));
        if let Some(rect) = self.map.get_mut(&node.node_id()) {
            if rect.width <= 0.0 {
                rect.width = implicit_width;
            }
            if rect.height <= 0.0 {
                rect.height = max_height;
            }
        }
    }

    fn layout_column(&mut self, node: &QmlObject, node_rect: Rect) {
        let spacing = number_prop(node, "spacing") as f32;
        let mut cursor = node_rect.y;
        let mut max_width: f32 = 0.0;
        for child in visual_children(node) {
            let rect = self.layout_object(&child, node_rect);
            let dx = node_rect.x - rect.x;
            let dy = cursor - rect.y;
            self.shift_subtree(&child, dx, dy);
            let height = self.rect_of(&child).height;
            max_width = max_width.max(self.rect_of(&child).width);
            cursor += height + spacing;
        }
        let implicit_height = (cursor - node_rect.y - spacing).max(0.0);
        self.implicit_sizes
            .insert(node.node_id(), (max_width, implicit_height));
        if let Some(rect) = self.map.get_mut(&node.node_id()) {
            if rect.width <= 0.0 {
                rect.width = max_width;
            }
            if rect.height <= 0.0 {
                rect.height = implicit_height;
            }
        }
    }

    fn layout_grid(&mut self, node: &QmlObject, node_rect: Rect) {
        let children = visual_children(node);
        if children.is_empty() {
            return;
        }
        let spacing_x = {
            let spacing = number_prop(node, "spacing") as f32;
            let column_spacing = number_prop(node, "columnSpacing") as f32;
            if column_spacing > 0.0 {
                column_spacing
            } else {
                spacing
            }
        };
        let spacing_y = {
            let spacing = number_prop(node, "spacing") as f32;
            let row_spacing = number_prop(node, "rowSpacing") as f32;
            if row_spacing > 0.0 {
                row_spacing
            } else {
                spacing
            }
        };
        let mut columns = number_prop(node, "columns") as usize;
        if columns == 0 {
            columns = (children.len() as f64).sqrt().ceil() as usize;
            columns = columns.max(1);
        }
        let mut cell_widths = vec![0.0f32; columns];
        let mut cell_heights = vec![0.0f32];
        let mut positions = Vec::new();
        for (index, child) in children.iter().enumerate() {
            let rect = self.layout_object(child, node_rect);
            let column = index % columns;
            let row = index / columns;
            cell_widths[column] = cell_widths[column].max(rect.width);
            if row >= cell_heights.len() {
                cell_heights.push(0.0);
            }
            cell_heights[row] = cell_heights[row].max(rect.height);
            positions.push((index, child.clone()));
        }
        for (index, child) in positions {
            let column = index % columns;
            let row = index / columns;
            let x =
                node_rect.x + cell_widths[..column].iter().sum::<f32>() + column as f32 * spacing_x;
            let y = node_rect.y + cell_heights[..row].iter().sum::<f32>() + row as f32 * spacing_y;
            let rect = self.rect_of(&child);
            self.shift_subtree(&child, x - rect.x, y - rect.y);
        }
        let total_width =
            cell_widths.iter().sum::<f32>() + (columns.saturating_sub(1)) as f32 * spacing_x;
        let total_height = cell_heights.iter().sum::<f32>()
            + (cell_heights.len().saturating_sub(1)) as f32 * spacing_y;
        self.implicit_sizes
            .insert(node.node_id(), (total_width, total_height));
        if let Some(rect) = self.map.get_mut(&node.node_id()) {
            if rect.width <= 0.0 {
                rect.width = total_width;
            }
            if rect.height <= 0.0 {
                rect.height = total_height;
            }
        }
    }

    fn layout_object(&mut self, node: &QmlObject, parent_rect: Rect) -> Rect {
        let id = node.node_id();
        if let Some(rect) = self.map.get(&id) {
            return *rect;
        }
        if !self.stack.insert(id) {
            return parent_rect;
        }

        let (visible, is_text, always_measure, is_image, is_positioner) = {
            let data = node.data();
            (
                data.property("visible")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                matches!(data.type_name.as_str(), "Text" | "TextInput" | "TextEdit"),
                matches!(data.type_name.as_str(), "Text" | "TextInput"),
                data.type_name == "Image",
                matches!(
                    data.type_name.as_str(),
                    "Row" | "Column" | "Grid" | "ListView" | "TreeView" | "Flickable"
                ),
            )
        };
        if !visible {
            let rect = Rect::new(parent_rect.x, parent_rect.y, 0.0, 0.0);
            self.map.insert(id, rect);
            self.stack.remove(&id);
            return rect;
        }

        let x = parent_rect.x + number_prop(node, "x") as f32;
        let y = parent_rect.y + number_prop(node, "y") as f32;
        let mut width = number_prop(node, "width") as f32;
        let mut height = number_prop(node, "height") as f32;

        if is_text && (always_measure || width <= 0.0 || height <= 0.0) {
            let wrap_mode = number_prop(node, "wrapMode") as i32;
            let wrap_width = if wrap_mode != 0 && width > 0.0 {
                Some(width)
            } else {
                None
            };
            let (implicit_width, implicit_height) = self.measure_text(node, wrap_width);
            if always_measure {
                self.implicit_sizes
                    .insert(id, (implicit_width, implicit_height));
            }
            if width <= 0.0 {
                width = implicit_width.max(number_prop(node, "implicitWidth") as f32);
            }
            if height <= 0.0 {
                height = implicit_height.max(number_prop(node, "implicitHeight") as f32);
            }
        }
        if is_image {
            let image = self.load_image(node);
            if let Some(image) = image {
                if width <= 0.0 {
                    width = image.width as f32;
                }
                if height <= 0.0 {
                    height = image.height as f32;
                }
            }
        }
        if width <= 0.0 {
            width = number_prop(node, "implicitWidth") as f32;
        }
        if height <= 0.0 {
            height = number_prop(node, "implicitHeight") as f32;
        }

        let mut rect = Rect::new(x, y, width.max(0.0), height.max(0.0));
        self.map.insert(id, rect);

        // Anchors are resolved after the intrinsic size is known but before
        // children are laid out.
        let anchored = self.apply_anchors(node, parent_rect, rect);
        if let Some(anchored) = anchored {
            rect = anchored;
            self.map.insert(id, rect);
        }

        if is_positioner {
            self.map.insert(id, rect);
            self.layout_children(node, rect);
            if let Some(updated) = self.map.get(&id) {
                if updated.width > rect.width || updated.height > rect.height {
                    rect = *updated;
                }
            }
        } else {
            for child in visual_children(node) {
                self.layout_object(&child, rect);
            }
        }

        self.stack.remove(&id);
        rect
    }

    fn measure_text(&mut self, node: &QmlObject, wrap_width: Option<f32>) -> (f32, f32) {
        let (text, font_size, family, bold, italic) = {
            let data = node.data();
            let is_plain = data.type_name == "Text";
            let raw = data.property("text").and_then(Value::as_str).unwrap_or("");
            let text = if is_plain {
                let text_format = data
                    .property("textFormat")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                if text_format == 1 || (text_format == 2 && raw.contains('<')) {
                    richtext::parse(raw).text
                } else {
                    raw.to_string()
                }
            } else if raw.is_empty() {
                data.property("placeholderText")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            } else {
                raw.to_string()
            };
            let font_size = data
                .property("font.pixelSize")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32;
            let family = data
                .property("font.family")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let bold = data
                .property("font.bold")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let italic = data
                .property("font.italic")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            (text, font_size, family, bold, italic)
        };
        self.text
            .measure(&text, font_size, &family, bold, italic, wrap_width)
    }

    fn anchor_target_rect(
        &mut self,
        target: Option<&QmlObject>,
        node_id: u64,
        parent: Rect,
    ) -> Option<Rect> {
        match target {
            Some(target) if target.node_id() == node_id => None,
            Some(target) => {
                if let Some(rect) = self.map.get(&target.node_id()) {
                    Some(*rect)
                } else {
                    Some(self.layout_object(target, parent))
                }
            }
            None => Some(parent),
        }
    }

    fn assign_implicit_width(&mut self, node: &QmlObject, parent: Rect) -> f32 {
        if matches!(
            node.data().type_name.as_str(),
            "Text" | "TextInput" | "TextEdit"
        ) {
            let (width, _) = self.measure_text(node, None);
            width
        } else {
            let _ = parent;
            self.rect_of(node).width
        }
    }

    fn apply_anchors(
        &mut self,
        node: &QmlObject,
        parent_rect: Rect,
        mut rect: Rect,
    ) -> Option<Rect> {
        let (
            fill,
            center_in,
            left_target,
            right_target,
            top_target,
            bottom_target,
            hcenter_target,
            vcenter_target,
            base_margin,
            left_margin,
            right_margin,
            top_margin,
            bottom_margin,
        ) = {
            let data = node.data();
            let anchor_ref = |name: &str| data.property(name).and_then(anchor_reference);
            let fill = data
                .property("anchors.fill")
                .and_then(Value::as_object)
                .cloned();
            let center_in = data
                .property("anchors.centerIn")
                .and_then(Value::as_object)
                .cloned();
            let left_target = anchor_ref("anchors.left");
            let right_target = anchor_ref("anchors.right");
            let top_target = anchor_ref("anchors.top");
            let bottom_target = anchor_ref("anchors.bottom");
            let hcenter_target = anchor_ref("anchors.horizontalCenter");
            let vcenter_target = anchor_ref("anchors.verticalCenter");
            if fill.is_none()
                && center_in.is_none()
                && left_target.is_none()
                && right_target.is_none()
                && top_target.is_none()
                && bottom_target.is_none()
                && hcenter_target.is_none()
                && vcenter_target.is_none()
            {
                return None;
            }
            let margin =
                |name: &str| data.property(name).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let base_margin = margin("anchors.margins");
            let margin_or = |name: &str, fallback: f32| {
                let value = margin(name);
                if value != 0.0 {
                    value
                } else {
                    fallback
                }
            };
            (
                fill,
                center_in,
                left_target,
                right_target,
                top_target,
                bottom_target,
                hcenter_target,
                vcenter_target,
                base_margin,
                margin_or("anchors.leftMargin", base_margin),
                margin_or("anchors.rightMargin", base_margin),
                margin_or("anchors.topMargin", base_margin),
                margin_or("anchors.bottomMargin", base_margin),
            )
        };
        let _ = base_margin;

        let parent = parent_rect;

        if let Some(target) = fill {
            if let Some(target_rect) =
                self.anchor_target_rect(Some(&target), node.node_id(), parent)
            {
                rect.x = target_rect.x + left_margin;
                rect.y = target_rect.y + top_margin;
                rect.width = (target_rect.width - left_margin - right_margin).max(0.0);
                rect.height = (target_rect.height - top_margin - bottom_margin).max(0.0);
                self.anchor_geometry.push(AnchorGeometry {
                    node_id: node.node_id(),
                    width: rect.width,
                    height: rect.height,
                    constrain_width: true,
                    constrain_height: true,
                });
                return Some(rect);
            }
        }
        if let Some(target) = center_in {
            if let Some(target_rect) =
                self.anchor_target_rect(Some(&target), node.node_id(), parent)
            {
                rect.x = target_rect.center_x() - rect.width / 2.0;
                rect.y = target_rect.center_y() - rect.height / 2.0;
                return Some(rect);
            }
        }

        let constrain_width = left_target.is_some() && right_target.is_some();
        let constrain_height = top_target.is_some() && bottom_target.is_some();
        let mut left = left_target.as_ref().and_then(|(target, edge)| {
            self.anchor_target_rect(Some(target), node.node_id(), parent)
                .map(|target| reference_x(target, *edge, AnchorEdge::Left) + left_margin)
        });
        let mut right = right_target.as_ref().and_then(|(target, edge)| {
            self.anchor_target_rect(Some(target), node.node_id(), parent)
                .map(|target| reference_x(target, *edge, AnchorEdge::Right) - right_margin)
        });
        if let Some((target, edge)) = hcenter_target.as_ref() {
            if let Some(target) = self.anchor_target_rect(Some(target), node.node_id(), parent) {
                let center = reference_x(target, *edge, AnchorEdge::HorizontalCenter);
                left = Some(center - rect.width / 2.0);
                right = Some(center + rect.width / 2.0);
            }
        }
        if let (Some(left), Some(right)) = (left, right) {
            rect.x = left;
            rect.width = (right - left).max(0.0);
        } else if let Some(left) = left {
            rect.x = left;
        } else if let Some(right) = right {
            rect.x = right - rect.width;
        }

        let mut top = top_target.as_ref().and_then(|(target, edge)| {
            self.anchor_target_rect(Some(target), node.node_id(), parent)
                .map(|target| reference_y(target, *edge, AnchorEdge::Top) + top_margin)
        });
        let mut bottom = bottom_target.as_ref().and_then(|(target, edge)| {
            self.anchor_target_rect(Some(target), node.node_id(), parent)
                .map(|target| reference_y(target, *edge, AnchorEdge::Bottom) - bottom_margin)
        });
        if let Some((target, edge)) = vcenter_target.as_ref() {
            if let Some(target) = self.anchor_target_rect(Some(target), node.node_id(), parent) {
                let center = reference_y(target, *edge, AnchorEdge::VerticalCenter);
                top = Some(center - rect.height / 2.0);
                bottom = Some(center + rect.height / 2.0);
            }
        }
        if let (Some(top), Some(bottom)) = (top, bottom) {
            rect.y = top;
            rect.height = (bottom - top).max(0.0);
        } else if let Some(top) = top {
            rect.y = top;
        } else if let Some(bottom) = bottom {
            rect.y = bottom - rect.height;
        }
        if constrain_width || constrain_height {
            self.anchor_geometry.push(AnchorGeometry {
                node_id: node.node_id(),
                width: rect.width,
                height: rect.height,
                constrain_width,
                constrain_height,
            });
        }
        Some(rect)
    }

    fn shift_subtree(&mut self, node: &QmlObject, dx: f32, dy: f32) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        if let Some(rect) = self.map.get_mut(&node.node_id()) {
            rect.x += dx;
            rect.y += dy;
        }
        for child in node.children() {
            self.shift_subtree(&child, dx, dy);
        }
    }

    fn rect_of(&self, node: &QmlObject) -> Rect {
        self.map.get(&node.node_id()).copied().unwrap_or_default()
    }

    fn load_image(&mut self, node: &QmlObject) -> Option<Rc<ImageData>> {
        load_image_shared(
            self.image_cache,
            &string_prop(node, "source"),
            &node.data().component.base_dir,
        )
    }
}

fn load_image_shared(
    image_cache: &mut ImageCache,
    source: &str,
    base_dir: &Path,
) -> Option<Rc<ImageData>> {
    #[cfg(not(feature = "images"))]
    {
        let _ = (image_cache, source, base_dir);
        None
    }
    #[cfg(feature = "images")]
    {
        if source.is_empty() || source.contains(":/") {
            return None;
        }
        let source = source.strip_prefix("file://").unwrap_or(source);
        let path = Path::new(source);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            base_dir.join(path)
        };
        let metadata = std::fs::metadata(&path).ok();
        let key = (
            path.clone(),
            metadata
                .as_ref()
                .map(|metadata| metadata.len())
                .unwrap_or(0),
            metadata.and_then(|metadata| metadata.modified().ok()),
        );
        if let Some(cached) = image_cache.get(&key) {
            return cached.clone();
        }
        let loaded = image::open(&path).ok().map(|image| {
            let image = image.to_rgba8();
            Rc::new(ImageData {
                width: image.width(),
                height: image.height(),
                pixels: image.into_raw(),
            })
        });
        if image_cache.len() >= 8 {
            image_cache.clear();
        }
        image_cache.insert(key, loaded.clone());
        loaded
    }
}

struct Painter<'a> {
    scene: &'a mut Scene,
    map: FastMap<u64, Rect>,
    text: &'a mut TextMeasurer,
    image_cache: &'a mut ImageCache,
    webview_images: &'a HashMap<u64, Rc<ImageData>>,
    content_sizes: FastMap<u64, (f32, f32)>,
}

impl<'a> Painter<'a> {
    fn paint_node(
        &mut self,
        node: &QmlObject,
        inherited_clip: Option<Rect>,
        opacity: f32,
        parent_transform: Transform2D,
    ) {
        let data = node.data();
        if !data
            .property("visible")
            .and_then(Value::as_bool)
            .unwrap_or(true)
        {
            return;
        }
        let node_opacity = data
            .property("opacity")
            .and_then(Value::as_f64)
            .unwrap_or(1.0) as f32;
        let opacity = (opacity * node_opacity).clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return;
        }
        let Some(rect) = self.map.get(&data.id).copied() else {
            return;
        };
        let transform = local_transform(&data, rect).then(parent_transform);
        let transformed_rect = transform_bounds(rect, transform);
        let clip = if data
            .property("clip")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || data.type_name == "ListView"
            || data.type_name == "TreeView"
        {
            Some(match inherited_clip {
                Some(clip) => clip.intersect(transformed_rect),
                None => transformed_rect,
            })
        } else {
            inherited_clip
        };
        let node_id = data.id;
        let enabled = is_effectively_enabled(node);

        match data.type_name.as_str() {
            "Rectangle" => {
                let radius = data
                    .property("radius")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0) as f32;
                let border_width = data
                    .property("border.width")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0) as f32;
                let border_color = data
                    .property("border.color")
                    .and_then(color_value)
                    .unwrap_or(Color::BLACK);
                if border_width > 0.0 && border_color.a > 0.0 {
                    self.scene.items.push(SceneItem::Rect {
                        node_id,
                        bounds: rect,
                        color: border_color,
                        gradient: None,
                        radius,
                        border_width,
                        clip: inherited_clip,
                        opacity,
                        transform,
                    });
                }
                let color = data
                    .property("color")
                    .and_then(color_value)
                    .unwrap_or(Color::WHITE);
                let gradient = gradient_for(&data);
                if color.a > 0.0 || gradient.is_some() {
                    let inner = if border_width > 0.0 {
                        Rect::new(
                            rect.x + border_width,
                            rect.y + border_width,
                            (rect.width - border_width * 2.0).max(0.0),
                            (rect.height - border_width * 2.0).max(0.0),
                        )
                    } else {
                        rect
                    };
                    let inner_radius = (radius - border_width).max(0.0);
                    self.scene.items.push(SceneItem::Rect {
                        node_id,
                        bounds: inner,
                        color,
                        gradient,
                        radius: inner_radius,
                        border_width: 0.0,
                        clip: inherited_clip,
                        opacity,
                        transform,
                    });
                }
            }
            "Image" => {
                if let Some(image) = self.load_image(node, &data.component.base_dir) {
                    let fill_mode = data
                        .property("fillMode")
                        .and_then(Value::as_i64)
                        .unwrap_or(0) as i32;
                    self.scene.items.push(SceneItem::Image {
                        node_id,
                        bounds: rect,
                        image,
                        fill_mode,
                        clip: inherited_clip,
                        opacity,
                        transform,
                    });
                }
            }
            "Text" => {
                let raw_text = data
                    .property("text")
                    .map(Value::display_string)
                    .unwrap_or_default();
                let text_format = data
                    .property("textFormat")
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let rich = text_format == 1 || (text_format == 2 && raw_text.contains('<'));
                let (text, color_spans) = if rich {
                    let parsed = richtext::parse(&raw_text);
                    (parsed.text, parsed.spans)
                } else {
                    (raw_text, Vec::new())
                };
                if !text.is_empty() {
                    let wrap_mode = data
                        .property("wrapMode")
                        .and_then(Value::as_i64)
                        .unwrap_or(0) as i32;
                    let scene_text = SceneText {
                        bounds: rect,
                        text,
                        color: data
                            .property("color")
                            .and_then(color_value)
                            .unwrap_or(Color::BLACK),
                        color_spans,
                        font_size: data
                            .property("font.pixelSize")
                            .and_then(Value::as_f64)
                            .unwrap_or(16.0) as f32,
                        font_family: data
                            .property("font.family")
                            .and_then(Value::as_str)
                            .unwrap_or("sans-serif")
                            .to_string(),
                        bold: data
                            .property("font.bold")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        italic: data
                            .property("font.italic")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        horizontal_alignment: data
                            .property("horizontalAlignment")
                            .and_then(Value::as_i64)
                            .unwrap_or(0) as i32,
                        vertical_alignment: data
                            .property("verticalAlignment")
                            .and_then(Value::as_i64)
                            .unwrap_or(0) as i32,
                        wrap_mode,
                        clip: inherited_clip,
                        opacity,
                        transform,
                        carets: Vec::new(),
                        cursor: None,
                        selection: None,
                        selection_color: Color::TRANSPARENT,
                        char_offset: 0,
                    };
                    self.scene.items.push(SceneItem::Text {
                        node_id,
                        text: scene_text,
                    });
                }
            }
            "TextInput" | "TextEdit" => {
                if enabled {
                    self.scene.input_areas.push(InputArea {
                        node_id,
                        bounds: rect,
                        clip,
                        kind: InputKind::TextInput,
                        transform,
                        content_width: 0.0,
                        content_height: 0.0,
                    });
                }
                let text = data
                    .property("text")
                    .map(Value::display_string)
                    .unwrap_or_default();
                let has_focus = data
                    .property("activeFocus")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let display = if text.is_empty() && !has_focus {
                    data.property("placeholderText")
                        .map(Value::display_string)
                        .unwrap_or_default()
                } else {
                    text.clone()
                };
                if !display.is_empty() || has_focus {
                    let font_size = data
                        .property("font.pixelSize")
                        .and_then(Value::as_f64)
                        .unwrap_or(16.0) as f32;
                    let font_family = data
                        .property("font.family")
                        .and_then(Value::as_str)
                        .unwrap_or("sans-serif")
                        .to_string();
                    let bold = data
                        .property("font.bold")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let italic = data
                        .property("font.italic")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let horizontal_alignment = data
                        .property("horizontalAlignment")
                        .and_then(Value::as_i64)
                        .unwrap_or(1) as i32;
                    let multiline = data.type_name == "TextEdit";
                    let vertical_alignment = if multiline { 0 } else { 0x80 };
                    let wrap_mode = data
                        .property("wrapMode")
                        .and_then(Value::as_i64)
                        .unwrap_or(0) as i32;
                    let wrap_width = (wrap_mode != 0 && rect.width > 0.0).then_some(rect.width);
                    let line_height = (font_size * 1.25).max(1.0);
                    let total_chars = display.chars().count();

                    // Large editors only need to shape and paint the lines that
                    // intersect the viewport.  The viewport is derived from the
                    // effective clip, so editors do not need non-Qt hints.
                    let (visible_top, visible_height) = match clip {
                        Some(parent_clip) => {
                            let visible = parent_clip.intersect(rect);
                            ((visible.y - rect.y).max(0.0), visible.height)
                        }
                        None => (0.0, rect.height),
                    };
                    let (render_text, char_start, char_end, text_offset) =
                        if multiline && wrap_mode == 0 && visible_height > 0.0 && total_chars > 0 {
                            let first_line = (visible_top / line_height).floor().max(0.0) as usize;
                            let visible_lines = (((visible_top - first_line as f32 * line_height
                                + visible_height)
                                / line_height)
                                .ceil() as usize)
                                .max(1)
                                + 1;
                            let (start, end) = visible_char_range(
                                &display,
                                first_line,
                                first_line.saturating_add(visible_lines),
                            );
                            let rendered = display
                                .chars()
                                .skip(start)
                                .take(end.saturating_sub(start))
                                .collect();
                            (rendered, start, end, first_line as f32 * line_height)
                        } else {
                            (display.clone(), 0, total_chars, 0.0)
                        };

                    let needs_measure = horizontal_alignment & 0xF != 0 || vertical_alignment != 0;
                    let (text_width, text_height) = if needs_measure {
                        self.text.measure(
                            &render_text,
                            font_size,
                            &font_family,
                            bold,
                            italic,
                            wrap_width,
                        )
                    } else {
                        (0.0, 0.0)
                    };
                    let horizontal_shift = match horizontal_alignment & 0xF {
                        2 => (rect.width - text_width).max(0.0),
                        4 => ((rect.width - text_width) / 2.0).max(0.0),
                        _ => 0.0,
                    };
                    let vertical_shift = if vertical_alignment & 0x40 != 0 {
                        (rect.height - text_height).max(0.0)
                    } else if vertical_alignment & 0x80 != 0 {
                        ((rect.height - text_height) / 2.0).max(0.0)
                    } else {
                        0.0
                    };
                    let mut carets = self.text.caret_positions(CaretLayout {
                        text: &render_text,
                        font_size,
                        family: &font_family,
                        bold,
                        italic,
                        wrap_width,
                        alignment: horizontal_alignment,
                    });
                    for caret in &mut carets {
                        caret.x += horizontal_shift;
                        caret.y += vertical_shift;
                    }
                    let cursor_position = data
                        .property("cursorPosition")
                        .and_then(Value::as_i64)
                        .unwrap_or(0)
                        .max(0) as usize;
                    let cursor_visible = data
                        .property("cursorVisible")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let local_cursor = (cursor_position >= char_start
                        && cursor_position <= char_end)
                        .then(|| cursor_position - char_start);
                    let selection_start = data
                        .property("selectionStart")
                        .and_then(Value::as_i64)
                        .unwrap_or(-1);
                    let selection_end = data
                        .property("selectionEnd")
                        .and_then(Value::as_i64)
                        .unwrap_or(-1);
                    let selection = (selection_start >= 0 && selection_end >= 0)
                        .then_some((
                            selection_start.min(selection_end) as usize,
                            selection_start.max(selection_end) as usize,
                        ))
                        .filter(|(start, end)| start != end)
                        .and_then(|(start, end)| {
                            let start = start.max(char_start);
                            let end = end.min(char_end);
                            (start < end).then(|| (start - char_start, end - char_start))
                        });
                    let text_clip = match clip {
                        Some(parent_clip) => parent_clip.intersect(rect),
                        None => rect,
                    };
                    let text_rect =
                        Rect::new(rect.x, rect.y + text_offset, rect.width, rect.height);
                    self.scene.items.push(SceneItem::Text {
                        node_id,
                        text: SceneText {
                            bounds: text_rect,
                            text: render_text,
                            color: data
                                .property("color")
                                .and_then(color_value)
                                .unwrap_or(Color::BLACK)
                                .with_alpha(if text.is_empty() { 0.45 } else { 1.0 }),
                            color_spans: Vec::new(),
                            font_size,
                            font_family,
                            bold,
                            italic,
                            horizontal_alignment,
                            vertical_alignment,
                            wrap_mode,
                            clip: Some(text_clip),
                            opacity,
                            transform,
                            carets,
                            cursor: (has_focus && cursor_visible)
                                .then_some(local_cursor)
                                .flatten(),
                            selection,
                            selection_color: data
                                .property("selectionColor")
                                .and_then(color_value)
                                .unwrap_or(Color::rgba(0.2, 0.45, 0.95, 0.35)),
                            char_offset: char_start,
                        },
                    });
                }
            }
            "ShaderEffect" => {
                let fragment_shader = data
                    .property("fragmentShader")
                    .map(Value::display_string)
                    .unwrap_or_default();
                if !fragment_shader.trim().is_empty() {
                    self.scene.items.push(SceneItem::ShaderEffect {
                        node_id,
                        bounds: rect,
                        fragment_shader,
                        color: data
                            .property("color")
                            .and_then(color_value)
                            .unwrap_or(Color::WHITE),
                        clip: inherited_clip,
                        opacity,
                        transform,
                    });
                }
            }
            "WebView" => {
                let background = data
                    .property("backgroundColor")
                    .and_then(color_value)
                    .unwrap_or(Color::WHITE);
                if background.a > 0.0 {
                    self.scene.items.push(SceneItem::Rect {
                        node_id,
                        bounds: rect,
                        color: background,
                        gradient: None,
                        radius: 0.0,
                        border_width: 0.0,
                        clip: inherited_clip,
                        opacity,
                        transform,
                    });
                }
                if let Some(image) = self.webview_images.get(&node_id) {
                    self.scene.items.push(SceneItem::Image {
                        node_id,
                        bounds: rect,
                        image: image.clone(),
                        fill_mode: 0,
                        clip: inherited_clip,
                        opacity,
                        transform,
                    });
                }
                if enabled {
                    self.scene.input_areas.push(InputArea {
                        node_id,
                        bounds: rect,
                        clip: Some(match inherited_clip {
                            Some(clip) => clip.intersect(transformed_rect),
                            None => transformed_rect,
                        }),
                        kind: InputKind::WebView,
                        transform,
                        content_width: 0.0,
                        content_height: 0.0,
                    });
                }
            }
            "MouseArea" => {
                if enabled {
                    self.scene.input_areas.push(InputArea {
                        node_id,
                        bounds: rect,
                        clip,
                        kind: InputKind::MouseArea,
                        transform,
                        content_width: 0.0,
                        content_height: 0.0,
                    });
                }
            }
            "ListView" | "TreeView" => {
                let (content_width, content_height) = self
                    .content_sizes
                    .get(&node_id)
                    .copied()
                    .unwrap_or((0.0, 0.0));
                if enabled {
                    self.scene.input_areas.push(InputArea {
                        node_id,
                        bounds: rect,
                        clip,
                        kind: InputKind::ListView,
                        transform,
                        content_width,
                        content_height,
                    });
                }
            }
            "Flickable" => {
                let (content_width, content_height) = self
                    .content_sizes
                    .get(&node_id)
                    .copied()
                    .unwrap_or((0.0, 0.0));
                if enabled {
                    self.scene.input_areas.push(InputArea {
                        node_id,
                        bounds: rect,
                        clip,
                        kind: InputKind::Flickable,
                        transform,
                        content_width,
                        content_height,
                    });
                }
            }
            _ if data.placeholder => {
                let border = Color::rgba(0.63, 0.66, 0.72, 0.85);
                let fill = Color::rgba(0.5, 0.55, 0.65, 0.14);
                self.scene.items.push(SceneItem::Rect {
                    node_id,
                    bounds: rect,
                    color: border,
                    gradient: None,
                    radius: 4.0,
                    border_width: 0.0,
                    clip: inherited_clip,
                    opacity,
                    transform,
                });
                if rect.width > 2.0 && rect.height > 2.0 {
                    self.scene.items.push(SceneItem::Rect {
                        node_id,
                        bounds: Rect::new(
                            rect.x + 1.0,
                            rect.y + 1.0,
                            rect.width - 2.0,
                            rect.height - 2.0,
                        ),
                        color: fill,
                        gradient: None,
                        radius: 3.0,
                        border_width: 0.0,
                        clip: inherited_clip,
                        opacity,
                        transform,
                    });
                }
                let text_clip = match clip {
                    Some(parent_clip) => parent_clip.intersect(rect),
                    None => rect,
                };
                self.scene.items.push(SceneItem::Text {
                    node_id,
                    text: SceneText {
                        bounds: rect,
                        text: format!("{} (placeholder)", data.type_name),
                        color: Color::rgba(0.72, 0.75, 0.82, 0.95),
                        color_spans: Vec::new(),
                        font_size: 11.0,
                        font_family: "sans-serif".to_string(),
                        bold: false,
                        italic: false,
                        horizontal_alignment: 4,
                        vertical_alignment: 0x80,
                        wrap_mode: 0,
                        clip: Some(text_clip),
                        opacity,
                        transform,
                        carets: Vec::new(),
                        cursor: None,
                        selection: None,
                        selection_color: Color::TRANSPARENT,
                        char_offset: 0,
                    },
                });
            }
            _ => {}
        }

        let mut children = visual_children(node);
        children.sort_by(|a, b| {
            number_prop(a, "z")
                .partial_cmp(&number_prop(b, "z"))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for child in children {
            self.paint_node(&child, clip, opacity, transform);
        }
    }

    fn load_image(&mut self, node: &QmlObject, base_dir: &Path) -> Option<Rc<ImageData>> {
        load_image_shared(self.image_cache, &string_prop(node, "source"), base_dir)
    }
}

fn gradient_for(data: &ObjectData) -> Option<GradientData> {
    let Value::Object(gradient) = data.property("gradient")? else {
        return None;
    };
    let gradient = gradient.data();
    if gradient.type_name != "Gradient" {
        return None;
    }
    let horizontal = gradient
        .property("orientation")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        == 1;
    let mut stops: Vec<GradientStopData> = gradient
        .children
        .iter()
        .filter_map(|child| {
            if child.data().type_name != "GradientStop" {
                return None;
            }
            let child = child.data();
            Some(GradientStopData {
                position: child
                    .property("position")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0) as f32,
                color: child
                    .property("color")
                    .and_then(color_value)
                    .unwrap_or(Color::BLACK),
            })
        })
        .collect();
    if stops.is_empty() {
        return None;
    }
    stops.sort_by(|a, b| a.position.total_cmp(&b.position));
    Some(GradientData { stops, horizontal })
}

fn local_transform(data: &ObjectData, rect: Rect) -> Transform2D {
    let center_x = rect.center_x();
    let center_y = rect.center_y();
    let rotation = data
        .property("rotation")
        .and_then(Value::as_f64)
        .unwrap_or(0.0) as f32;
    let scale = data
        .property("scale")
        .and_then(Value::as_f64)
        .unwrap_or(1.0) as f32;
    let mut transform = Transform2D::translation(-center_x, -center_y)
        .then(Transform2D::rotation(rotation))
        .then(Transform2D::scale(scale, scale))
        .then(Transform2D::translation(center_x, center_y));

    if let Some(value) = data.property("transform") {
        match value {
            Value::List(items) => {
                for item in items {
                    apply_transform_item(rect, &mut transform, item);
                }
            }
            item @ Value::Object(_) => apply_transform_item(rect, &mut transform, item),
            _ => {}
        }
    }
    transform
}

fn apply_transform_item(rect: Rect, transform: &mut Transform2D, item: &Value) {
    let Value::Object(object) = item else {
        return;
    };
    let child = object.data();
    if !crate::builtins::is_transform_type(&child.type_name) {
        return;
    }
    let origin_x = rect.x
        + child
            .property("origin.x")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32;
    let origin_y = rect.y
        + child
            .property("origin.y")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32;
    let local = match child.type_name.as_str() {
        "Rotation" => Transform2D::rotation(
            child
                .property("angle")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32,
        ),
        "Scale" => Transform2D::scale(
            child
                .property("xScale")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32,
            child
                .property("yScale")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32,
        ),
        "Translate" => Transform2D::translation(
            child.property("x").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            child.property("y").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        ),
        _ => Transform2D::IDENTITY,
    };
    *transform = transform.then(
        Transform2D::translation(-origin_x, -origin_y)
            .then(local)
            .then(Transform2D::translation(origin_x, origin_y)),
    );
}

fn transform_bounds(rect: Rect, transform: Transform2D) -> Rect {
    if transform.is_identity() {
        return rect;
    }
    let corners = [
        transform.apply(rect.x, rect.y),
        transform.apply(rect.right(), rect.y),
        transform.apply(rect.x, rect.bottom()),
        transform.apply(rect.right(), rect.bottom()),
    ];
    let min_x = corners.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let max_x = corners
        .iter()
        .map(|p| p.0)
        .fold(f32::NEG_INFINITY, f32::max);
    let min_y = corners.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let max_y = corners
        .iter()
        .map(|p| p.1)
        .fold(f32::NEG_INFINITY, f32::max);
    Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

pub(crate) fn layout_carets(buffer: &Buffer, default_line_height: f32) -> Vec<TextCaret> {
    let mut line_starts = Vec::with_capacity(buffer.lines.len());
    let mut char_offset = 0usize;
    for line in &buffer.lines {
        line_starts.push(char_offset);
        char_offset += line.text().chars().count() + 1;
    }
    let total_chars = char_offset.saturating_sub(1);

    let mut carets = Vec::new();
    let mut seen = HashSet::new();
    let mut saw_run = false;
    let mut last_run = None;
    for run in buffer.layout_runs() {
        saw_run = true;
        last_run = Some((run.line_top, run.line_height, run.line_w));
        let Some(&line_start) = line_starts.get(run.line_i) else {
            continue;
        };
        for glyph in run.glyphs {
            let start = glyph.start.min(run.text.len());
            let end = glyph.end.min(run.text.len());
            push_caret(
                &mut carets,
                &mut seen,
                TextCaret {
                    index: line_start + run.text[..start].chars().count(),
                    x: glyph.x,
                    y: run.line_top,
                    line_height: run.line_height,
                },
            );
            let end_x = if run.rtl { glyph.x } else { glyph.x + glyph.w };
            push_caret(
                &mut carets,
                &mut seen,
                TextCaret {
                    index: line_start + run.text[..end].chars().count(),
                    x: end_x,
                    y: run.line_top,
                    line_height: run.line_height,
                },
            );
        }
        let run_end_index = run
            .glyphs
            .last()
            .map(|glyph| line_start + run.text[..glyph.end.min(run.text.len())].chars().count())
            .unwrap_or(line_start);
        push_caret(
            &mut carets,
            &mut seen,
            TextCaret {
                index: run_end_index,
                x: run.line_w,
                y: run.line_top,
                line_height: run.line_height,
            },
        );
    }

    if !saw_run {
        push_caret(
            &mut carets,
            &mut seen,
            TextCaret {
                index: 0,
                x: 0.0,
                y: 0.0,
                line_height: default_line_height,
            },
        );
    } else if !carets.iter().any(|caret| caret.index == total_chars) {
        let (y, line_height, width) = last_run.unwrap_or((0.0, default_line_height, 0.0));
        push_caret(
            &mut carets,
            &mut seen,
            TextCaret {
                index: total_chars,
                x: width,
                y,
                line_height,
            },
        );
    }
    carets
}

type CaretKey = (usize, i64, i64);

fn push_caret(carets: &mut Vec<TextCaret>, seen: &mut HashSet<CaretKey>, caret: TextCaret) {
    let key: CaretKey = (
        caret.index,
        (caret.x * 100.0).round() as i64,
        (caret.y * 100.0).round() as i64,
    );
    if seen.insert(key) {
        carets.push(caret);
    }
}

fn visual_children(node: &QmlObject) -> Vec<QmlObject> {
    let data = node.data();
    data.children
        .iter()
        .filter(|child| !is_nonvisual_type(&child.data().type_name))
        .cloned()
        .collect()
}

fn is_effectively_enabled(node: &QmlObject) -> bool {
    let mut current = Some(node.clone());
    while let Some(node) = current {
        if !node
            .data()
            .property("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true)
        {
            return false;
        }
        current = node.parent();
    }
    true
}

fn is_nonvisual_type(type_name: &str) -> bool {
    matches!(
        type_name,
        "SystemPalette"
            | "Repeater"
            | "ListElement"
            | "ListModel"
            | "ObjectModel"
            | "DelegateModel"
            | "Component"
            | "Timer"
            | "Shortcut"
            | "Connections"
            | "QtObject"
            | "Binding"
            | "Gradient"
            | "GradientStop"
            | "NumberAnimation"
            | "PropertyAnimation"
            | "ColorAnimation"
            | "SequentialAnimation"
            | "ParallelAnimation"
            | "FrameAnimation"
            | "Rotation"
            | "Scale"
            | "Translate"
            | "State"
            | "PropertyChanges"
            | "Transition"
            | "Behavior"
    )
}

fn number_prop(node: &QmlObject, name: &str) -> f64 {
    node.data()
        .property(name)
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

fn bool_prop(node: &QmlObject, name: &str) -> bool {
    node.data()
        .property(name)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn string_prop(node: &QmlObject, name: &str) -> String {
    node.data()
        .property(name)
        .map(Value::display_string)
        .unwrap_or_default()
}

fn visible_char_range(text: &str, first_line: usize, last_line: usize) -> (usize, usize) {
    let total = text.chars().count();
    let mut line = 0usize;
    let mut start = None;
    let mut end = total;
    for (index, ch) in text.chars().enumerate() {
        if line == first_line && start.is_none() {
            start = Some(index);
        }
        if line == last_line {
            end = index;
            break;
        }
        if ch == '\n' {
            line += 1;
        }
    }
    let start = start.unwrap_or(total);
    (start.min(total), end.min(total))
}

fn color_value(value: &Value) -> Option<Color> {
    match value {
        Value::Color(color) => Some(*color),
        Value::String(value) => Color::parse(value),
        _ => None,
    }
}

// Keep model_from_value linked; it is used by the engine and this module in
// feature combinations where the scene builder is the only renderer consumer.
#[allow(dead_code)]
fn _model_value(value: &Value) -> bool {
    model_from_value(value).is_some()
}
