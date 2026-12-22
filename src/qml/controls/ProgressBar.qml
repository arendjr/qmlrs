import QtQuick 2.15
import QtQuick.Controls 2.15

// Determinate progress indicator driven by from/to/value.
Control {
    id: root

    property real from: 0
    property real to: 1
    property real value: 0
    property int orientation: 1

    property real position: Math.abs(root.to - root.from) < 0.000001 ? 0 : Math.max(0, Math.min(1, (root.value - root.from) / (root.to - root.from)))

    width: implicitWidth
    height: implicitHeight
    implicitWidth: orientation === 1 ? 200 : 12
    implicitHeight: orientation === 1 ? 8 : 200

    Rectangle {
        id: background
        anchors.fill: parent
        radius: Math.min(root.width, root.height) / 2
        color: root.palette.mid
    }

    Rectangle {
        id: fill
        x: 0
        y: root.orientation === 1 ? 0 : root.height * (1 - root.position)
        width: root.orientation === 1 ? root.width * root.position : root.width
        height: root.orientation === 1 ? root.height : root.height * root.position
        radius: Math.min(root.width, root.height) / 2
        color: root.enabled ? root.palette.highlight : root.palette.midlight
    }
}
