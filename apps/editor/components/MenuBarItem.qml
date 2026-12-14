import QtQuick 2.15
import "Theme.js" as Theme

// Top-level menu bar button (File, View, Window, Help).
Rectangle {
    id: root

    property string label: ""
    property bool active: false
    property var palette: Theme.dark

    signal triggered

    height: parent ? parent.height : 30
    color: root.active || mouse.containsMouse ? root.palette.hover : "#00000000"

    Text {
        anchors.centerIn: parent
        text: root.label
        color: root.active ? root.palette.accent : root.palette.text
        font.pixelSize: 12
    }

    Rectangle {
        anchors.bottom: parent.bottom
        x: 8
        width: parent.width - 16
        height: 2
        radius: 1
        color: root.palette.accent
        visible: root.active
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: 13
        onClicked: root.triggered()
    }
}
