import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style progress bar.
Control {
    id: root

    property real from: 0
    property real to: 1
    property real value: 0
    property bool indeterminate: false

    property real ratio: root.to === root.from ? 0 : Math.max(0, Math.min(1, (root.value - Math.min(root.from, root.to)) / (Math.max(root.from, root.to) - Math.min(root.from, root.to))))
    property real indeterminateOffset: 0

    implicitWidth: 200
    implicitHeight: 8

    NumberAnimation {
        target: root
        property: "indeterminateOffset"
        running: root.indeterminate
        loops: Animation.Infinite
        from: 0.0
        to: 1.0
        duration: 1200
    }

    Rectangle {
        anchors.fill: parent
        radius: root.height / 2
        color: root.palette.mid
    }

    Rectangle {
        id: bar
        y: 0
        height: root.height
        radius: root.height / 2
        color: root.enabled ? root.palette.highlight : root.palette.midlight
        width: root.indeterminate ? root.width * 0.35 : root.width * root.ratio
        x: root.indeterminate ? (root.width - width) * root.indeterminateOffset : 0
    }
}
