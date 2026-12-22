//! QML types that ship inside qmlrs and need no import path.
//!
//! `FileDialog` is feature-gated because its native bridge pulls in optional
//! dependencies; the Qt Quick Controls subset is plain QML on top of built-in
//! QtQuick and `Control` types.

pub(crate) fn controls_source(type_name: &str) -> Option<&'static str> {
    match type_name {
        "Label" => Some(include_str!("qml/controls/Label.qml")),
        "Button" => Some(include_str!("qml/controls/Button.qml")),
        "CheckBox" => Some(include_str!("qml/controls/CheckBox.qml")),
        "TextField" => Some(include_str!("qml/controls/TextField.qml")),
        _ => None,
    }
}

pub(crate) fn controls_path(type_name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from("<qmlrs>").join(format!("{type_name}.qml"))
}
