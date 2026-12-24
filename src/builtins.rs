use crate::object::{PropertyMap, PropertySlot};
use crate::parser::PropertyKind;
use crate::theme::{Palette, PALETTE_ROLES};
use crate::value::{Color, Value};

pub(crate) fn is_builtin(type_name: &str) -> bool {
    matches!(
        type_name,
        "Item"
            | "Rectangle"
            | "Text"
            | "Image"
            | "MouseArea"
            | "Row"
            | "Column"
            | "Grid"
            | "Repeater"
            | "ListView"
            | "TreeView"
            | "Flickable"
            | "TextInput"
            | "TextEdit"
            | "Timer"
            | "Shortcut"
            | "Window"
            | "ApplicationWindow"
            | "QtObject"
            | "Component"
            | "Connections"
            | "ListModel"
            | "ListElement"
            | "ObjectModel"
            | "DelegateModel"
            | "Binding"
            | "Gradient"
            | "GradientStop"
            | "FocusScope"
            | "Loader"
            | "NumberAnimation"
            | "PropertyAnimation"
            | "ColorAnimation"
            | "SequentialAnimation"
            | "ParallelAnimation"
            | "FrameAnimation"
            | "Rotation"
            | "Scale"
            | "Translate"
            | "ShaderEffect"
            | "State"
            | "StateChangeScript"
            | "PropertyChanges"
            | "Transition"
            | "Behavior"
            | "WebView"
            | "Control"
            | "SystemPalette"
    )
}

pub(crate) fn is_animation_type(type_name: &str) -> bool {
    matches!(
        type_name,
        "NumberAnimation"
            | "PropertyAnimation"
            | "ColorAnimation"
            | "SequentialAnimation"
            | "ParallelAnimation"
            | "FrameAnimation"
    )
}

pub(crate) fn is_animation_group(type_name: &str) -> bool {
    matches!(type_name, "SequentialAnimation" | "ParallelAnimation")
}

#[cfg(feature = "renderer")]
pub(crate) fn is_transform_type(type_name: &str) -> bool {
    matches!(type_name, "Rotation" | "Scale" | "Translate")
}

#[cfg(feature = "qml-parser")]
pub(crate) fn accepts_module(module: &str) -> bool {
    module.starts_with("QtQuick")
        || module.starts_with("QtQml")
        || module == "Qt"
        || module == "QtQml.Models"
        || module == "QtQuick.Window"
        || module == "QtQuick.Layouts"
        || module == "QtQuick.Controls"
        || module.starts_with("QtWebView")
        || module.starts_with("QtWebEngine")
}

/// Parameter names of signals exposed by built-in QML types.
pub(crate) fn builtin_signal_parameters(
    type_name: &str,
    signal: &str,
) -> Option<&'static [&'static str]> {
    if type_name != "WebView" {
        return None;
    }
    match signal {
        "loadingChanged" => Some(&["loadRequest"]),
        "titleChanged" => Some(&["title"]),
        "urlChanged" => Some(&["url"]),
        "loadProgressChanged" => Some(&["loadProgress"]),
        "httpUserAgentChanged" => Some(&["userAgent"]),
        "cookieAdded" | "cookieRemoved" => Some(&["domain", "name"]),
        _ => None,
    }
}

/// Signals declared by built-in QML types, for the JavaScript object bridge.
pub(crate) fn builtin_signals(
    type_name: &str,
) -> &'static [(&'static str, &'static [&'static str])] {
    if type_name == "WebView" {
        &[
            ("loadingChanged", &["loadRequest"]),
            ("titleChanged", &["title"]),
            ("urlChanged", &["url"]),
            ("loadProgressChanged", &["loadProgress"]),
            ("httpUserAgentChanged", &["userAgent"]),
            ("cookieAdded", &["domain", "name"]),
            ("cookieRemoved", &["domain", "name"]),
        ]
    } else {
        &[]
    }
}

pub(crate) fn default_properties(type_name: &str) -> PropertyMap {
    let mut props = PropertyMap::with_hasher(Default::default());
    match type_name {
        "ListModel" => {
            props.insert("count".into(), number(0.0));
        }
        "ListElement" | "QtObject" | "Component" => {}
        "SystemPalette" => {
            let palette = Palette::light();
            for role in PALETTE_ROLES {
                if let Some(value) = palette.role(role) {
                    props.insert((*role).into(), color(value));
                }
            }
            props.insert("colorGroup".into(), number(0.0));
        }
        "Control" => {
            add_item_defaults(&mut props);
            add_palette_defaults(&mut props);
            props.insert(
                "palette".into(),
                PropertySlot::new(Value::Undefined, PropertyKind::Var),
            );
            add_control_font_defaults(&mut props);
            props.insert("padding".into(), number(0.0));
            props.insert("leftPadding".into(), number(0.0));
            props.insert("rightPadding".into(), number(0.0));
            props.insert("topPadding".into(), number(0.0));
            props.insert("bottomPadding".into(), number(0.0));
            props.insert("horizontalPadding".into(), number(0.0));
            props.insert("verticalPadding".into(), number(0.0));
            props.insert("spacing".into(), number(0.0));
            props.insert("hoverEnabled".into(), boolean(false));
            props.insert("hovered".into(), boolean(false));
            props.insert("pressed".into(), boolean(false));
            props.insert("focus".into(), boolean(false));
            props.insert("activeFocus".into(), boolean(false));
            props.insert("wheelEnabled".into(), boolean(false));
        }
        "Timer" => {
            props.insert("interval".into(), number(1000.0));
            props.insert("repeat".into(), boolean(false));
            props.insert("running".into(), boolean(false));
            props.insert("triggeredOnStart".into(), boolean(false));
        }
        "Window" | "ApplicationWindow" => {
            props.insert("title".into(), string("qmlrs"));
            props.insert("icon".into(), string(""));
            props.insert("width".into(), number(640.0));
            props.insert("height".into(), number(480.0));
            props.insert("color".into(), color(Color::WHITE));
            props.insert("visible".into(), boolean(true));
            props.insert("x".into(), number(0.0));
            props.insert("y".into(), number(0.0));
            props.insert("opacity".into(), number(1.0));
            props.insert("state".into(), string(""));
            props.insert("states".into(), list());
            props.insert("transitions".into(), list());
        }
        "Connections" => {
            props.insert("target".into(), undefined());
            props.insert("ignoreUnknownSignals".into(), boolean(false));
        }
        "Shortcut" => {
            props.insert("sequence".into(), string(""));
            props.insert("sequences".into(), list());
            props.insert("enabled".into(), boolean(true));
            props.insert("autoRepeat".into(), boolean(true));
            props.insert("context".into(), number(2.0));
        }
        "Binding" => {
            props.insert("target".into(), undefined());
            props.insert("property".into(), string(""));
            props.insert("value".into(), undefined());
            props.insert("when".into(), boolean(true));
        }
        "Loader" => {
            props.insert("source".into(), string(""));
            props.insert("sourceComponent".into(), undefined());
            props.insert(
                "item".into(),
                PropertySlot::new(Value::Null, PropertyKind::Var),
            );
            props.insert("active".into(), boolean(true));
            props.insert("asynchronous".into(), boolean(false));
        }
        "Gradient" => {
            props.insert("orientation".into(), number(0.0));
        }
        "GradientStop" => {
            props.insert("position".into(), number(0.0));
            props.insert("color".into(), color(Color::BLACK));
        }
        "State" => {
            props.insert("name".into(), string(""));
            props.insert("when".into(), undefined());
            props.insert("extend".into(), string(""));
        }
        "StateChangeScript" => {
            props.insert("name".into(), string(""));
            props.insert("script".into(), undefined());
            props.insert("source".into(), undefined());
        }
        "PropertyChanges" => {
            props.insert("target".into(), undefined());
            props.insert("restoreEntryValues".into(), boolean(true));
            props.insert("explicit".into(), boolean(false));
        }
        "Transition" => {
            props.insert("from".into(), string("*"));
            props.insert("to".into(), string("*"));
            props.insert("enabled".into(), boolean(true));
        }
        "Behavior" => {
            props.insert("property".into(), string(""));
            props.insert("enabled".into(), boolean(true));
        }
        "NumberAnimation"
        | "PropertyAnimation"
        | "ColorAnimation"
        | "SequentialAnimation"
        | "ParallelAnimation" => {
            add_animation_defaults(&mut props);
        }
        "FrameAnimation" => {
            add_animation_defaults(&mut props);
            props.insert("fps".into(), number(0.0));
        }
        "Rotation" => {
            props.insert("angle".into(), number(0.0));
            props.insert("axis.x".into(), number(0.0));
            props.insert("axis.y".into(), number(0.0));
            props.insert("axis.z".into(), number(1.0));
            props.insert("origin.x".into(), number(0.0));
            props.insert("origin.y".into(), number(0.0));
        }
        "Scale" => {
            props.insert("xScale".into(), number(1.0));
            props.insert("yScale".into(), number(1.0));
            props.insert("origin.x".into(), number(0.0));
            props.insert("origin.y".into(), number(0.0));
        }
        "Translate" => {
            props.insert("x".into(), number(0.0));
            props.insert("y".into(), number(0.0));
        }
        "ShaderEffect" => {
            add_item_defaults(&mut props);
            props.insert("fragmentShader".into(), string(""));
            props.insert("color".into(), color(Color::WHITE));
            props.insert("live".into(), boolean(true));
        }
        "WebView" => {
            add_item_defaults(&mut props);
            props.insert("url".into(), string(""));
            props.insert("loading".into(), boolean(false));
            props.insert("loadProgress".into(), number(0.0));
            props.insert("title".into(), string(""));
            props.insert("canGoBack".into(), boolean(false));
            props.insert("canGoForward".into(), boolean(false));
            props.insert("httpUserAgent".into(), string(""));
            props.insert("backgroundColor".into(), color(Color::WHITE));
            props.insert("zoomFactor".into(), number(1.0));
            props.insert("activeFocus".into(), boolean(false));
            props.insert("activeFocusOnPress".into(), boolean(true));
            props.insert("settings.allowFileAccess".into(), boolean(true));
            props.insert("settings.javaScriptEnabled".into(), boolean(true));
            props.insert(
                "settings.localContentCanAccessFileUrls".into(),
                boolean(true),
            );
            props.insert("settings.localStorageEnabled".into(), boolean(true));
        }
        _ => {
            add_item_defaults(&mut props);
            match type_name {
                "Rectangle" => {
                    props.insert("color".into(), color(Color::WHITE));
                    props.insert("radius".into(), number(0.0));
                    props.insert("border.color".into(), color(Color::BLACK));
                    props.insert("border.width".into(), number(0.0));
                    props.insert(
                        "gradient".into(),
                        PropertySlot::new(Value::Null, PropertyKind::Var),
                    );
                }
                "Text" => {
                    props.insert("text".into(), string(""));
                    props.insert("color".into(), color(Color::BLACK));
                    props.insert("font.pixelSize".into(), number(16.0));
                    props.insert("font.family".into(), string("sans-serif"));
                    props.insert("font.bold".into(), boolean(false));
                    props.insert("font.italic".into(), boolean(false));
                    props.insert("font.weight".into(), number(400.0));
                    props.insert("font.letterSpacing".into(), number(0.0));
                    props.insert("horizontalAlignment".into(), number(0.0));
                    props.insert("verticalAlignment".into(), number(0.0));
                    props.insert("wrapMode".into(), number(0.0));
                    props.insert("elide".into(), number(0.0));
                    props.insert("lineHeight".into(), number(1.0));
                    props.insert("textFormat".into(), number(0.0));
                }
                "TextEdit" => {
                    props.insert("text".into(), string(""));
                    props.insert("placeholderText".into(), string(""));
                    props.insert("color".into(), color(Color::BLACK));
                    props.insert("font.pixelSize".into(), number(16.0));
                    props.insert("font.family".into(), string("sans-serif"));
                    props.insert("font.bold".into(), boolean(false));
                    props.insert("font.italic".into(), boolean(false));
                    props.insert("wrapMode".into(), number(0.0));
                    props.insert("horizontalAlignment".into(), number(0.0));
                    props.insert("readOnly".into(), boolean(false));
                    props.insert("activeFocus".into(), boolean(false));
                    props.insert("cursorPosition".into(), number(0.0));
                    props.insert("cursorVisible".into(), boolean(true));
                    props.insert("selectionStart".into(), number(-1.0));
                    props.insert("selectionEnd".into(), number(-1.0));
                    props.insert("selectedText".into(), string(""));
                    props.insert("selectByMouse".into(), boolean(true));
                    props.insert(
                        "selectionColor".into(),
                        color(Color::rgba(0.2, 0.45, 0.95, 0.35)),
                    );
                }
                "TextInput" => {
                    props.insert("text".into(), string(""));
                    props.insert("placeholderText".into(), string(""));
                    props.insert("color".into(), color(Color::BLACK));
                    props.insert(
                        "selectionColor".into(),
                        color(Color::rgba(0.2, 0.45, 0.95, 0.35)),
                    );
                    props.insert("selectedTextColor".into(), color(Color::WHITE));
                    props.insert("cursorVisible".into(), boolean(true));
                    props.insert("cursorPosition".into(), number(0.0));
                    props.insert("selectionStart".into(), number(-1.0));
                    props.insert("selectionEnd".into(), number(-1.0));
                    props.insert("selectedText".into(), string(""));
                    props.insert("selectByMouse".into(), boolean(true));
                    props.insert("readOnly".into(), boolean(false));
                    props.insert("activeFocus".into(), boolean(false));
                    props.insert("echoMode".into(), number(0.0));
                    props.insert("horizontalAlignment".into(), number(0.0));
                    props.insert("verticalAlignment".into(), number(0x80 as f64));
                    props.insert("font.pixelSize".into(), number(16.0));
                    props.insert("font.family".into(), string("sans-serif"));
                    props.insert("font.bold".into(), boolean(false));
                    props.insert("font.italic".into(), boolean(false));
                }
                "Image" => {
                    props.insert("source".into(), string(""));
                    props.insert("fillMode".into(), number(0.0));
                    props.insert("status".into(), number(0.0));
                    props.insert("progress".into(), number(0.0));
                    props.insert("asynchronous".into(), boolean(false));
                    props.insert("sourceSize.width".into(), number(0.0));
                    props.insert("sourceSize.height".into(), number(0.0));
                    props.insert("cache".into(), boolean(true));
                    props.insert("smooth".into(), boolean(true));
                }
                "MouseArea" => {
                    props.insert("pressed".into(), boolean(false));
                    props.insert("containsMouse".into(), boolean(false));
                    props.insert("mouseX".into(), number(0.0));
                    props.insert("mouseY".into(), number(0.0));
                    props.insert("hoverEnabled".into(), boolean(false));
                    props.insert("acceptedButtons".into(), number(1.0));
                    props.insert("cursorShape".into(), number(0.0));
                }
                "Row" => {
                    props.insert("spacing".into(), number(0.0));
                    props.insert("layoutDirection".into(), number(0.0));
                }
                "Column" => {
                    props.insert("spacing".into(), number(0.0));
                    props.insert("layoutDirection".into(), number(0.0));
                }
                "Grid" => {
                    props.insert("columns".into(), number(0.0));
                    props.insert("rows".into(), number(0.0));
                    props.insert("spacing".into(), number(0.0));
                    props.insert("rowSpacing".into(), number(0.0));
                    props.insert("columnSpacing".into(), number(0.0));
                    props.insert("flow".into(), number(0.0));
                }
                "Repeater" => {
                    props.insert("model".into(), undefined());
                    props.insert("delegate".into(), undefined());
                    props.insert("count".into(), number(0.0));
                }
                "Flickable" => {
                    props.insert("contentX".into(), number(0.0));
                    props.insert("contentY".into(), number(0.0));
                    props.insert("contentWidth".into(), number(0.0));
                    props.insert("contentHeight".into(), number(0.0));
                    props.insert("interactive".into(), boolean(true));
                    props.insert("flickableDirection".into(), number(0.0));
                    props.insert("boundsBehavior".into(), number(0.0));
                    props.insert("clip".into(), boolean(true));
                }
                "ListView" | "TreeView" => {
                    props.insert("model".into(), undefined());
                    props.insert("delegate".into(), undefined());
                    props.insert("spacing".into(), number(0.0));
                    props.insert("contentY".into(), number(0.0));
                    props.insert("contentX".into(), number(0.0));
                    props.insert("contentWidth".into(), number(0.0));
                    props.insert("contentHeight".into(), number(0.0));
                    props.insert("currentIndex".into(), number(-1.0));
                    props.insert("count".into(), number(0.0));
                    props.insert("orientation".into(), number(0.0));
                    if type_name == "TreeView" {
                        props.insert("indentation".into(), number(20.0));
                    }
                    props.insert("cacheBuffer".into(), number(0.0));
                    props.insert("clip".into(), boolean(true));
                }
                "Loader" => {}
                _ => {}
            }
        }
    }
    props
}

fn add_animation_defaults(props: &mut PropertyMap) {
    props.insert("running".into(), boolean(false));
    props.insert("paused".into(), boolean(false));
    props.insert("loops".into(), number(1.0));
    props.insert("duration".into(), number(250.0));
    props.insert("delay".into(), number(0.0));
    props.insert("target".into(), undefined());
    props.insert("property".into(), string(""));
    props.insert("properties".into(), string(""));
    props.insert("from".into(), undefined());
    props.insert("to".into(), undefined());
    props.insert("easing".into(), number(0.0));
}

fn add_item_defaults(props: &mut PropertyMap) {
    props.insert("x".into(), number(0.0));
    props.insert("y".into(), number(0.0));
    props.insert("width".into(), number(0.0));
    props.insert("height".into(), number(0.0));
    props.insert("implicitWidth".into(), number(0.0));
    props.insert("implicitHeight".into(), number(0.0));
    props.insert("visible".into(), boolean(true));
    props.insert("enabled".into(), boolean(true));
    props.insert("opacity".into(), number(1.0));
    props.insert("clip".into(), boolean(false));
    props.insert("z".into(), number(0.0));
    props.insert("rotation".into(), number(0.0));
    props.insert("scale".into(), number(1.0));
    props.insert("transform".into(), list());
    props.insert("state".into(), string(""));
    props.insert("states".into(), list());
    props.insert("transitions".into(), list());
    props.insert(
        "anchors.fill".into(),
        PropertySlot::new(Value::Null, PropertyKind::Var),
    );
    props.insert(
        "anchors.centerIn".into(),
        PropertySlot::new(Value::Null, PropertyKind::Var),
    );
    props.insert("anchors.left".into(), undefined());
    props.insert("anchors.right".into(), undefined());
    props.insert("anchors.top".into(), undefined());
    props.insert("anchors.bottom".into(), undefined());
    props.insert("anchors.horizontalCenter".into(), undefined());
    props.insert("anchors.verticalCenter".into(), undefined());
    props.insert("anchors.leftMargin".into(), number(0.0));
    props.insert("anchors.rightMargin".into(), number(0.0));
    props.insert("anchors.topMargin".into(), number(0.0));
    props.insert("anchors.bottomMargin".into(), number(0.0));
    props.insert("anchors.margins".into(), number(0.0));
}

fn add_palette_defaults(props: &mut PropertyMap) {
    let palette = Palette::light();
    for role in PALETTE_ROLES {
        if let Some(value) = palette.role(role) {
            props.insert(format!("palette.{role}"), color(value));
        }
    }
}

fn add_control_font_defaults(props: &mut PropertyMap) {
    props.insert("font.pixelSize".into(), number(16.0));
    props.insert("font.family".into(), string("sans-serif"));
    props.insert("font.bold".into(), boolean(false));
    props.insert("font.italic".into(), boolean(false));
    props.insert("font.weight".into(), number(400.0));
    props.insert("font.letterSpacing".into(), number(0.0));
}

/// Default properties shared by every visual item.  Application-defined QML
/// components are item-like containers, so they use this as their base.
pub(crate) fn item_default_properties() -> PropertyMap {
    let mut props = PropertyMap::with_hasher(Default::default());
    add_item_defaults(&mut props);
    props
}

/// Property kind inferred from a literal default value.
pub(crate) fn kind_for_value(value: &Value) -> PropertyKind {
    match value {
        Value::Bool(_) => PropertyKind::Bool,
        Value::Number(_) => PropertyKind::Real,
        Value::String(_) => PropertyKind::String,
        Value::Color(_) => PropertyKind::Color,
        Value::List(_) => PropertyKind::List,
        _ => PropertyKind::Var,
    }
}

pub(crate) fn default_value(kind: PropertyKind) -> Value {
    match kind {
        PropertyKind::Var => Value::Undefined,
        PropertyKind::Int | PropertyKind::Real => Value::Number(0.0),
        PropertyKind::Bool => Value::Bool(false),
        PropertyKind::String | PropertyKind::Url => Value::String(String::new()),
        PropertyKind::Color => Value::Color(Color::TRANSPARENT),
        PropertyKind::List => Value::List(Vec::new()),
        PropertyKind::Alias => Value::Undefined,
    }
}

fn number(value: f64) -> PropertySlot {
    PropertySlot::new(Value::Number(value), PropertyKind::Real)
}

fn boolean(value: bool) -> PropertySlot {
    PropertySlot::new(Value::Bool(value), PropertyKind::Bool)
}

fn string(value: &str) -> PropertySlot {
    PropertySlot::new(Value::String(value.to_string()), PropertyKind::String)
}

fn undefined() -> PropertySlot {
    PropertySlot::new(Value::Undefined, PropertyKind::Var)
}

fn list() -> PropertySlot {
    PropertySlot::new(Value::List(Vec::new()), PropertyKind::List)
}

fn color(value: Color) -> PropertySlot {
    PropertySlot::new(Value::Color(value), PropertyKind::Color)
}
