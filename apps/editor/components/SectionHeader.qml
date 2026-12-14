import QtQuick 2.15
import "Theme.js" as Theme

Rectangle {
    id: section

    property string title: ""
    property int count: 0
    property bool expanded: true
    property var palette: Theme.dark

    signal toggled

    height: 30
    color: "#00000000"

    Text {
        x: 2
        y: 0
        width: 16
        height: 30
        text: section.expanded ? "▾" : "▸"
        color: section.palette.muted
        font.pixelSize: 11
        verticalAlignment: Text.AlignVCenter
    }

    Text {
        x: 20
        y: 0
        width: parent.width - 62
        height: 30
        text: section.title.toUpperCase()
        color: section.palette.muted
        font.pixelSize: 9
        font.bold: true
        font.letterSpacing: 1.2
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    Badge {
        anchors.right: parent.right
        anchors.rightMargin: 2
        anchors.verticalCenter: parent.verticalCenter
        text: "" + section.count
        tint: section.palette.faint
        palette: section.palette
    }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        onClicked: section.toggled()
    }
}
