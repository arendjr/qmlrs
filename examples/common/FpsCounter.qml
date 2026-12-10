import QtQuick 2.15

Rectangle {
    id: counter
    width: 104
    height: 30
    radius: 15
    color: "#cc0c1428"
    border.width: 1
    border.color: "#334363"
    z: 100

    FrameAnimation {
        id: frameCounter
        running: true
    }

    Text {
        anchors.centerIn: parent
        text: frameCounter.fps.toFixed(0) + " FPS"
        color: "#9fb3e6"
        font.pixelSize: 12
        font.bold: true
    }
}
