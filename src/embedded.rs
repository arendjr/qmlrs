//! QML types that ship inside qmlrs and need no import path.
//!
//! `FileDialog` is feature-gated because its native bridge pulls in optional
//! dependencies; the Qt Quick Controls subset is plain QML on top of built-in
//! QtQuick and `Control` types.

pub(crate) fn controls_source(type_name: &str) -> Option<&'static str> {
    match type_name {
        "Label" => Some(include_str!("qml/controls/Label.qml")),
        "Button" => Some(include_str!("qml/controls/Button.qml")),
        "ToolButton" => Some(include_str!("qml/controls/ToolButton.qml")),
        "RoundButton" => Some(include_str!("qml/controls/RoundButton.qml")),
        "CheckBox" => Some(include_str!("qml/controls/CheckBox.qml")),
        "RadioButton" => Some(include_str!("qml/controls/RadioButton.qml")),
        "Switch" => Some(include_str!("qml/controls/Switch.qml")),
        "Slider" => Some(include_str!("qml/controls/Slider.qml")),
        "ProgressBar" => Some(include_str!("qml/controls/ProgressBar.qml")),
        "TextField" => Some(include_str!("qml/controls/TextField.qml")),
        "TextArea" => Some(include_str!("qml/controls/TextArea.qml")),
        _ => None,
    }
}

pub(crate) fn controls_path(type_name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from("<qmlrs>").join(format!("{type_name}.qml"))
}
