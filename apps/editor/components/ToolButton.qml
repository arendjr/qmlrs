import QtQuick 2.15
import "Theme.js" as Theme

Rectangle {
    id: root

    property string text: ""
    property string icon: ""
    property bool active: false
    property bool primary: false
    property bool subtle: false
    property var palette: Theme.dark

    signal clicked

    width: text.length > 0 ? (icon.length > 0 ? 106 : 88) : 34
    height: 32
    radius: 6
    color: root.primary ? (mouse.containsMouse ? root.palette.accentHover : root.palette.accent) : root.active ? root.palette.hover : (mouse.containsMouse ? root.palette.hover : "#00000000")
    border.width: root.primary || root.subtle ? 0 : 1
    border.color: root.active ? root.palette.accent : root.palette.border
    opacity: mouse.containsMouse || root.active || root.primary ? 1.0 : 0.92

    Behavior on color {
        ColorAnimation {
            duration: 110
        }
    }

    Text {
        anchors.centerIn: parent
        text: (root.icon.length > 0 ? root.icon + "  " : "") + root.text
        color: root.primary ? root.palette.accentText : root.palette.text
        font.pixelSize: root.icon.length > 0 && root.text.length === 0 ? 15 : 11
        font.bold: root.primary || root.active
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        onClicked: root.clicked()
    }
}
