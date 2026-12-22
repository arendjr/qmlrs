import QtQuick 2.15
import QtQuick.Controls 2.15
import "Theme.js" as Theme

Rectangle {
    id: root

    property var palette: Theme.dark

    width: 78
    height: 24
    radius: 12
    color: root.palette.panelAlt
    border.width: 1
    border.color: root.palette.border

    FrameAnimation {
        id: counter
        running: root.visible
    }

    Text {
        anchors.centerIn: parent
        text: counter.fps.toFixed(0) + " FPS"
        color: counter.fps >= 55 ? root.palette.green : counter.fps >= 30 ? root.palette.yellow : root.palette.red
        font.pixelSize: 10
        font.bold: true
    }
}
