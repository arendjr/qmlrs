use std::fmt;
use std::rc::Rc;

use indexmap::IndexMap;

use crate::model::ModelHandle;
use crate::object::{ExternalObject, QObjectRef, QmlObject};

/// A color in premultiplied-independent sRGB space.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl fmt::Debug for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Color({}, {}, {}, {})", self.r, self.g, self.b, self.a)
    }
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Self = Self::rgb(0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::rgb(1.0, 1.0, 1.0);
    pub const RED: Self = Self::rgb(1.0, 0.0, 0.0);
    pub const GREEN: Self = Self::rgb(0.0, 0.5, 0.0);
    pub const BLUE: Self = Self::rgb(0.0, 0.0, 1.0);
    pub const GRAY: Self = Self::rgb(0.5, 0.5, 0.5);

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub fn to_rgba8(self) -> [u8; 4] {
        [
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }

    pub fn to_linear(self) -> [f32; 4] {
        fn channel(value: f32) -> f32 {
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        [
            channel(self.r.clamp(0.0, 1.0)),
            channel(self.g.clamp(0.0, 1.0)),
            channel(self.b.clamp(0.0, 1.0)),
            self.a.clamp(0.0, 1.0),
        ]
    }

    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        if input.is_empty() {
            return None;
        }
        if let Some(hex) = input.strip_prefix('#') {
            return Self::parse_hex(hex);
        }
        if let Some(inner) = input
            .strip_prefix("rgba(")
            .or_else(|| input.strip_prefix("rgb("))
            .and_then(|s| s.strip_suffix(')'))
        {
            let parts: Vec<_> = inner
                .split([',', ' '])
                .filter(|s| !s.trim().is_empty())
                .collect();
            if parts.len() == 3 || parts.len() == 4 {
                let parse = |value: &str, percent: bool| -> Option<f32> {
                    let value = value.trim();
                    if percent || value.ends_with('%') {
                        value
                            .trim_end_matches('%')
                            .parse::<f32>()
                            .ok()
                            .map(|v| v / 100.0)
                    } else {
                        value.parse::<f32>().ok()
                    }
                };
                let r = parse(parts[0], false)?;
                let g = parse(parts[1], false)?;
                let b = parse(parts[2], false)?;
                let a = if parts.len() == 4 {
                    parse(parts[3], false)?
                } else {
                    1.0
                };
                return Some(Self::rgba(r, g, b, a));
            }
        }
        let (name, alpha) = match input.split_once(' ') {
            Some((name, alpha)) => (name, alpha.trim().parse::<f32>().ok()),
            None => (input, None),
        };
        let base = named_color(name.to_ascii_lowercase().replace('_', "").as_str())?;
        Some(Self {
            a: alpha.unwrap_or(base.a),
            ..base
        })
    }

    fn parse_hex(hex: &str) -> Option<Self> {
        let digits: Vec<u8> = hex
            .chars()
            .map(|c| c.to_digit(16).map(|v| v as u8))
            .collect::<Option<_>>()?;
        match digits.len() {
            3 => Some(Self::rgb(
                digits[0] as f32 * 17.0 / 255.0,
                digits[1] as f32 * 17.0 / 255.0,
                digits[2] as f32 * 17.0 / 255.0,
            )),
            4 => Some(Self::rgba(
                digits[0] as f32 * 17.0 / 255.0,
                digits[1] as f32 * 17.0 / 255.0,
                digits[2] as f32 * 17.0 / 255.0,
                digits[3] as f32 * 17.0 / 255.0,
            )),
            6 => Some(Self::from_rgba8(
                digits[0] * 16 + digits[1],
                digits[2] * 16 + digits[3],
                digits[4] * 16 + digits[5],
                255,
            )),
            8 => {
                // QML follows the CSS #AARRGGBB convention.
                Some(Self::from_rgba8(
                    digits[2] * 16 + digits[3],
                    digits[4] * 16 + digits[5],
                    digits[6] * 16 + digits[7],
                    digits[0] * 16 + digits[1],
                ))
            }
            _ => None,
        }
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self { a: alpha, ..self }
    }

    pub fn to_css(self) -> String {
        let [r, g, b, a] = self.to_rgba8();
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("rgba({r},{g},{b},{:.3})", a as f32 / 255.0)
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_css())
    }
}

impl Value {
    /// Convenience constructor for a QML object value.
    pub fn map<I, K>(entries: I) -> Self
    where
        I: IntoIterator<Item = (K, Value)>,
        K: Into<String>,
    {
        Self::Map(
            entries
                .into_iter()
                .map(|(name, value)| (name.into(), value))
                .collect(),
        )
    }
}

impl From<Color> for Value {
    fn from(value: Color) -> Self {
        Self::Color(value)
    }
}

/// A dynamically typed QML value.
#[derive(Clone, Default)]
pub enum Value {
    #[default]
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Color(Color),
    List(Vec<Value>),
    Map(IndexMap<String, Value>),
    Object(QmlObject),
    Model(ModelHandle),
    ObjectRef(QObjectRef),
    External(ExternalObject),
    Component(crate::component::Component),
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Undefined, Self::Undefined) | (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Color(a), Self::Color(b)) => a == b,
            (Self::List(a), Self::List(b)) => a == b,
            (Self::Map(a), Self::Map(b)) => a == b,
            (Self::Object(a), Self::Object(b)) => a == b,
            (Self::Model(a), Self::Model(b)) => match (&a.inner, &b.inner) {
                (crate::model::ModelInner::Qml(a), crate::model::ModelInner::Qml(b)) => {
                    Rc::ptr_eq(a, b)
                }
                (crate::model::ModelInner::Rust(a), crate::model::ModelInner::Rust(b)) => {
                    Rc::ptr_eq(a, b)
                }
                _ => false,
            },
            (Self::ObjectRef(a), Self::ObjectRef(b)) => a == b,
            (Self::External(a), Self::External(b)) => a.id == b.id,
            (Self::Component(a), Self::Component(b)) => Rc::ptr_eq(&a.decl, &b.decl),
            _ => false,
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Undefined => write!(f, "undefined"),
            Self::Null => write!(f, "null"),
            Self::Bool(v) => write!(f, "{v}"),
            Self::Number(v) => write!(f, "{v}"),
            Self::String(v) => write!(f, "{v:?}"),
            Self::Color(v) => write!(f, "{v:?}"),
            Self::List(v) => f.debug_list().entries(v).finish(),
            Self::Map(v) => f.debug_map().entries(v).finish(),
            Self::Object(v) => write!(f, "QmlObject({})", v.type_name()),
            Self::Model(v) => write!(f, "Model({} rows)", v.row_count()),
            Self::ObjectRef(v) => write!(f, "QObjectRef({})", v.type_name()),
            Self::External(v) => write!(f, "RustObject({})", v.type_name()),
            Self::Component(v) => write!(f, "Component({})", v.type_name()),
        }
    }
}

impl Value {
    pub fn is_undefined(&self) -> bool {
        matches!(self, Self::Undefined)
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            Self::Number(v) => Some(*v != 0.0),
            Self::String(v) => Some(!v.is_empty()),
            Self::Null | Self::Undefined => Some(false),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(v) => Some(*v),
            Self::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            Self::String(v) => v.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        self.as_f64().map(|v| v as i64)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&QmlObject> {
        match self {
            Self::Object(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_model(&self) -> Option<&ModelHandle> {
        match self {
            Self::Model(v) => Some(v),
            _ => None,
        }
    }

    pub fn display_string(&self) -> String {
        match self {
            Self::Undefined => "undefined".into(),
            Self::Null => "null".into(),
            Self::Bool(v) => v.to_string(),
            Self::Number(v) => {
                if v.is_finite() && v.fract() == 0.0 && v.abs() < 9e15 {
                    format!("{}", *v as i64)
                } else {
                    v.to_string()
                }
            }
            Self::String(v) => v.clone(),
            Self::Color(v) => v.to_css(),
            Self::List(v) => v
                .iter()
                .map(Value::display_string)
                .collect::<Vec<_>>()
                .join(","),
            Self::Map(v) => {
                let mut entries = Vec::new();
                for (key, value) in v {
                    entries.push(format!("\"{key}\":{}", quote_json(value)));
                }
                format!("{{{}}}", entries.join(","))
            }
            Self::Object(v) => format!("QmlObject({})", v.type_name()),
            Self::Model(v) => format!("Model({} rows)", v.row_count()),
            Self::ObjectRef(v) => format!("QObjectRef({})", v.type_name()),
            Self::External(v) => format!("RustObject({})", v.type_name()),
            Self::Component(v) => format!("Component({})", v.type_name()),
        }
    }
}

fn quote_json(value: &Value) -> String {
    match value {
        Value::String(v) => format!("{v:?}"),
        Value::Bool(v) => v.to_string(),
        Value::Number(v) => v.to_string(),
        _ => format!("{:?}", value),
    }
}

impl From<()> for Value {
    fn from(_: ()) -> Self {
        Self::Null
    }
}
impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}
impl From<i8> for Value {
    fn from(value: i8) -> Self {
        Self::Number(value as f64)
    }
}
impl From<i16> for Value {
    fn from(value: i16) -> Self {
        Self::Number(value as f64)
    }
}
impl From<i32> for Value {
    fn from(value: i32) -> Self {
        Self::Number(value as f64)
    }
}
impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Self::Number(value as f64)
    }
}
impl From<isize> for Value {
    fn from(value: isize) -> Self {
        Self::Number(value as f64)
    }
}
impl From<u8> for Value {
    fn from(value: u8) -> Self {
        Self::Number(value as f64)
    }
}
impl From<u16> for Value {
    fn from(value: u16) -> Self {
        Self::Number(value as f64)
    }
}
impl From<u32> for Value {
    fn from(value: u32) -> Self {
        Self::Number(value as f64)
    }
}
impl From<u64> for Value {
    fn from(value: u64) -> Self {
        Self::Number(value as f64)
    }
}
impl From<usize> for Value {
    fn from(value: usize) -> Self {
        Self::Number(value as f64)
    }
}
impl From<f32> for Value {
    fn from(value: f32) -> Self {
        Self::Number(value as f64)
    }
}
impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Self::Number(value)
    }
}
impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}
impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}
impl From<QmlObject> for Value {
    fn from(value: QmlObject) -> Self {
        Self::Object(value)
    }
}
impl From<ModelHandle> for Value {
    fn from(value: ModelHandle) -> Self {
        Self::Model(value)
    }
}
impl From<QObjectRef> for Value {
    fn from(value: QObjectRef) -> Self {
        Self::ObjectRef(value)
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(value) => value.into(),
            None => Self::Null,
        }
    }
}
impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(value: Vec<T>) -> Self {
        Self::List(value.into_iter().map(Into::into).collect())
    }
}

/// Conversion from a QML [`Value`] into a Rust property type.
///
/// Used by `#[derive(QObject)]` when QML assigns to a writable property.
/// Implement this trait for custom property types; qmlrs provides
/// implementations for primitives, strings, colors, options, lists, QML
/// objects and models.
pub trait FromValue: Sized {
    fn from_value(value: Value) -> Option<Self>;
}

impl FromValue for Value {
    fn from_value(value: Value) -> Option<Self> {
        Some(value)
    }
}

impl FromValue for bool {
    fn from_value(value: Value) -> Option<Self> {
        value.as_bool()
    }
}

macro_rules! from_value_int {
    ($($ty:ty),* $(,)?) => {
        $(
            impl FromValue for $ty {
                fn from_value(value: Value) -> Option<Self> {
                    <$ty>::try_from(value.as_i64()?).ok()
                }
            }
        )*
    };
}

from_value_int!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl FromValue for f32 {
    fn from_value(value: Value) -> Option<Self> {
        value.as_f64().map(|number| number as f32)
    }
}

impl FromValue for f64 {
    fn from_value(value: Value) -> Option<Self> {
        value.as_f64()
    }
}

impl FromValue for String {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::String(string) => Some(string),
            Value::Undefined | Value::Null => Some(String::new()),
            other => Some(other.display_string()),
        }
    }
}

impl FromValue for Rc<str> {
    fn from_value(value: Value) -> Option<Self> {
        String::from_value(value).map(Rc::from)
    }
}

impl FromValue for Color {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::Color(color) => Some(color),
            Value::String(string) => Color::parse(&string),
            _ => None,
        }
    }
}

impl FromValue for QmlObject {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::Object(object) => Some(object),
            _ => None,
        }
    }
}

impl FromValue for ModelHandle {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::Model(model) => Some(model),
            _ => None,
        }
    }
}

impl<T: FromValue> FromValue for Option<T> {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::Undefined | Value::Null => Some(None),
            other => T::from_value(other).map(Some),
        }
    }
}

impl<T: FromValue> FromValue for Vec<T> {
    fn from_value(value: Value) -> Option<Self> {
        match value {
            Value::List(values) => values.into_iter().map(T::from_value).collect(),
            Value::Undefined | Value::Null => Some(Vec::new()),
            _ => None,
        }
    }
}

/// Convert values using the loose coercion rules QML applies to typed
/// properties.
pub(crate) fn coerce(value: Value, target: &Value) -> Value {
    match target {
        Value::String(_) if !matches!(value, Value::Undefined | Value::Null) => {
            Value::String(value.display_string())
        }
        Value::Number(_) => {
            if let Some(number) = value.as_f64() {
                Value::Number(number)
            } else {
                Value::Number(0.0)
            }
        }
        Value::Bool(_) => Value::Bool(value.as_bool().unwrap_or(false)),
        Value::Color(_) => match &value {
            Value::Color(color) => Value::Color(*color),
            Value::String(s) => Color::parse(s)
                .map(Value::Color)
                .unwrap_or(Value::Color(Color::TRANSPARENT)),
            _ => Value::Color(Color::TRANSPARENT),
        },
        _ => value,
    }
}

fn named_color(name: &str) -> Option<Color> {
    let color = match name {
        "transparent" => Color::TRANSPARENT,
        "aliceblue" => rgb(240, 248, 255),
        "antiquewhite" => rgb(250, 235, 215),
        "aqua" => rgb(0, 255, 255),
        "aquamarine" => rgb(127, 255, 212),
        "azure" => rgb(240, 255, 255),
        "beige" => rgb(245, 245, 220),
        "bisque" => rgb(255, 228, 196),
        "black" => Color::BLACK,
        "blanchedalmond" => rgb(255, 235, 205),
        "blue" => rgb(0, 0, 255),
        "blueviolet" => rgb(138, 43, 226),
        "brown" => rgb(165, 42, 42),
        "burlywood" => rgb(222, 184, 135),
        "cadetblue" => rgb(95, 158, 160),
        "chartreuse" => rgb(127, 255, 0),
        "chocolate" => rgb(210, 105, 30),
        "coral" => rgb(255, 127, 80),
        "cornflowerblue" => rgb(100, 149, 237),
        "cornsilk" => rgb(255, 248, 220),
        "crimson" => rgb(220, 20, 60),
        "cyan" => rgb(0, 255, 255),
        "darkblue" => rgb(0, 0, 139),
        "darkcyan" => rgb(0, 139, 139),
        "darkgoldenrod" => rgb(184, 134, 11),
        "darkgray" | "darkgrey" => rgb(169, 169, 169),
        "darkgreen" => rgb(0, 100, 0),
        "darkkhaki" => rgb(189, 183, 107),
        "darkmagenta" => rgb(139, 0, 139),
        "darkolivegreen" => rgb(85, 107, 47),
        "darkorange" => rgb(255, 140, 0),
        "darkorchid" => rgb(153, 50, 204),
        "darkred" => rgb(139, 0, 0),
        "darksalmon" => rgb(233, 150, 122),
        "darkseagreen" => rgb(143, 188, 143),
        "darkslateblue" => rgb(72, 61, 139),
        "darkslategray" | "darkslategrey" => rgb(47, 79, 79),
        "darkturquoise" => rgb(0, 206, 209),
        "darkviolet" => rgb(148, 0, 211),
        "deeppink" => rgb(255, 20, 147),
        "deepskyblue" => rgb(0, 191, 255),
        "dimgray" | "dimgrey" => rgb(105, 105, 105),
        "dodgerblue" => rgb(30, 144, 255),
        "firebrick" => rgb(178, 34, 34),
        "floralwhite" => rgb(255, 250, 240),
        "forestgreen" => rgb(34, 139, 34),
        "fuchsia" => rgb(255, 0, 255),
        "gainsboro" => rgb(220, 220, 220),
        "ghostwhite" => rgb(248, 248, 255),
        "gold" => rgb(255, 215, 0),
        "goldenrod" => rgb(218, 165, 32),
        "gray" | "grey" => rgb(128, 128, 128),
        "green" => rgb(0, 128, 0),
        "greenyellow" => rgb(173, 255, 47),
        "honeydew" => rgb(240, 255, 240),
        "hotpink" => rgb(255, 105, 180),
        "indianred" => rgb(205, 92, 92),
        "indigo" => rgb(75, 0, 130),
        "ivory" => rgb(255, 255, 240),
        "khaki" => rgb(240, 230, 140),
        "lavender" => rgb(230, 230, 250),
        "lavenderblush" => rgb(255, 240, 245),
        "lawngreen" => rgb(124, 252, 0),
        "lemonchiffon" => rgb(255, 250, 205),
        "lightblue" => rgb(173, 216, 230),
        "lightcoral" => rgb(240, 128, 128),
        "lightcyan" => rgb(224, 255, 255),
        "lightgoldenrodyellow" => rgb(250, 250, 210),
        "lightgray" | "lightgrey" => rgb(211, 211, 211),
        "lightgreen" => rgb(144, 238, 144),
        "lightpink" => rgb(255, 182, 193),
        "lightsalmon" => rgb(255, 160, 122),
        "lightseagreen" => rgb(32, 178, 170),
        "lightskyblue" => rgb(135, 206, 250),
        "lightslategray" | "lightslategrey" => rgb(119, 136, 153),
        "lightsteelblue" => rgb(176, 196, 222),
        "lightyellow" => rgb(255, 255, 224),
        "lime" => rgb(0, 255, 0),
        "limegreen" => rgb(50, 205, 50),
        "linen" => rgb(250, 240, 230),
        "magenta" => rgb(255, 0, 255),
        "maroon" => rgb(128, 0, 0),
        "mediumaquamarine" => rgb(102, 205, 170),
        "mediumblue" => rgb(0, 0, 205),
        "mediumorchid" => rgb(186, 85, 211),
        "mediumpurple" => rgb(147, 112, 219),
        "mediumseagreen" => rgb(60, 179, 113),
        "mediumslateblue" => rgb(123, 104, 238),
        "mediumspringgreen" => rgb(0, 250, 154),
        "mediumturquoise" => rgb(72, 209, 204),
        "mediumvioletred" => rgb(199, 21, 133),
        "midnightblue" => rgb(25, 25, 112),
        "mintcream" => rgb(245, 255, 250),
        "mistyrose" => rgb(255, 228, 225),
        "moccasin" => rgb(255, 228, 181),
        "navajowhite" => rgb(255, 222, 173),
        "navy" => rgb(0, 0, 128),
        "oldlace" => rgb(253, 245, 230),
        "olive" => rgb(128, 128, 0),
        "olivedrab" => rgb(107, 142, 35),
        "orange" => rgb(255, 165, 0),
        "orangered" => rgb(255, 69, 0),
        "orchid" => rgb(218, 112, 214),
        "palegoldenrod" => rgb(238, 232, 170),
        "palegreen" => rgb(152, 251, 152),
        "paleturquoise" => rgb(175, 238, 238),
        "palevioletred" => rgb(219, 112, 147),
        "papayawhip" => rgb(255, 239, 213),
        "peachpuff" => rgb(255, 218, 185),
        "peru" => rgb(205, 133, 63),
        "pink" => rgb(255, 192, 203),
        "plum" => rgb(221, 160, 221),
        "powderblue" => rgb(176, 224, 230),
        "purple" => rgb(128, 0, 128),
        "rebeccapurple" => rgb(102, 51, 153),
        "red" => Color::RED,
        "rosybrown" => rgb(188, 143, 143),
        "royalblue" => rgb(65, 105, 225),
        "saddlebrown" => rgb(139, 69, 19),
        "salmon" => rgb(250, 128, 114),
        "sandybrown" => rgb(244, 164, 96),
        "seagreen" => rgb(46, 139, 87),
        "seashell" => rgb(255, 245, 238),
        "sienna" => rgb(160, 82, 45),
        "silver" => rgb(192, 192, 192),
        "skyblue" => rgb(135, 206, 235),
        "slateblue" => rgb(106, 90, 205),
        "slategray" | "slategrey" => rgb(112, 128, 144),
        "snow" => rgb(255, 250, 250),
        "springgreen" => rgb(0, 255, 127),
        "steelblue" => rgb(70, 130, 180),
        "tan" => rgb(210, 180, 140),
        "teal" => rgb(0, 128, 128),
        "thistle" => rgb(216, 191, 216),
        "tomato" => rgb(255, 99, 71),
        "turquoise" => rgb(64, 224, 208),
        "violet" => rgb(238, 130, 238),
        "wheat" => rgb(245, 222, 179),
        "white" => Color::WHITE,
        "whitesmoke" => rgb(245, 245, 245),
        "yellow" => rgb(255, 255, 0),
        "yellowgreen" => rgb(154, 205, 50),
        _ => return None,
    };
    Some(color)
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

impl From<Rc<str>> for Value {
    fn from(value: Rc<str>) -> Self {
        Self::String(value.to_string())
    }
}
