import QtQuick 2.15
import QtQuick.Controls 2.15
import "Theme.js" as Theme

Rectangle {
    id: root

    property string text: ""
    property color tint: Theme.dark.accent
    property var palette: Theme.dark

    width: label.implicitWidth + 14
    height: 19
    radius: 9.5
    color: root.palette.panelAlt
    border.width: 1
    border.color: root.tint

    Text {
        id: label
        anchors.centerIn: parent
        text: root.text
        color: root.tint
        font.pixelSize: 9
        font.bold: true
    }
}
