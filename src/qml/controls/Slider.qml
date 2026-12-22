import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style slider supporting horizontal and vertical orientations.
Control {
    id: root

    property real from: 0
    property real to: 1
    property real value: 0
    property real stepSize: 0
    property int orientation: Qt.Horizontal
    property bool live: true
    property bool hovered: mouse.containsMouse
    property bool pressed: mouse.pressed

    signal moved

    property real ratio: root.to === root.from ? 0 : Math.max(0, Math.min(1, (root.value - Math.min(root.from, root.to)) / (Math.max(root.from, root.to) - Math.min(root.from, root.to))))
    property int handleSize: 18

    leftPadding: 0
    rightPadding: 0
    topPadding: 0
    bottomPadding: 0
    hoverEnabled: true

    implicitWidth: root.orientation === Qt.Horizontal ? 200 : 24
    implicitHeight: root.orientation === Qt.Horizontal ? 24 : 200

    function setFromPointer(pointerX, pointerY) {
        const horizontal = root.orientation === Qt.Horizontal;
        const length = horizontal ? root.width : root.height;
        if (length <= 0)
            return;
        let position = horizontal ? pointerX : pointerY;
        let fraction = Math.max(0, Math.min(1, position / length));
        if (!horizontal)
            fraction = 1 - fraction;
        const low = Math.min(root.from, root.to);
        const high = Math.max(root.from, root.to);
        let next = low + fraction * (high - low);
        if (root.stepSize > 0)
            next = low + Math.round((next - low) / root.stepSize) * root.stepSize;
        next = Math.max(low, Math.min(high, next));
        if (next !== root.value) {
            root.value = next;
            root.moved();
        }
    }

    Rectangle {
        id: track
        x: root.orientation === Qt.Horizontal ? root.handleSize / 2 : (root.width - thickness) / 2
        y: root.orientation === Qt.Horizontal ? (root.height - thickness) / 2 : root.handleSize / 2
        width: root.orientation === Qt.Horizontal ? Math.max(0, root.width - root.handleSize) : thickness
        height: root.orientation === Qt.Horizontal ? thickness : Math.max(0, root.height - root.handleSize)
        radius: thickness / 2
        color: root.palette.mid

        property int thickness: 4
    }

    Rectangle {
        id: fill
        radius: track.radius
        color: root.enabled ? root.palette.highlight : root.palette.mid
        x: track.x
        y: track.y
        width: root.orientation === Qt.Horizontal ? track.width * root.ratio : track.width
        height: root.orientation === Qt.Horizontal ? track.height : track.height * root.ratio
    }

    Rectangle {
        id: handle
        width: root.handleSize
        height: root.handleSize
        radius: root.handleSize / 2
        border.width: 1
        border.color: root.activeFocus ? root.palette.accent : root.palette.mid
        color: !root.enabled ? root.palette.button : root.pressed ? root.palette.highlight : root.palette.button
        x: root.orientation === Qt.Horizontal ? root.ratio * Math.max(0, root.width - width) : (root.width - width) / 2
        y: root.orientation === Qt.Horizontal ? (root.height - height) / 2 : (1 - root.ratio) * Math.max(0, root.height - height)
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.enabled ? 13 : 0
        onPressed: root.setFromPointer(mouseX, mouseY)
        onPositionChanged: {
            if (mouse.pressed)
                root.setFromPointer(mouseX, mouseY);
        }
        onReleased: {
            if (!root.live)
                root.setFromPointer(mouseX, mouseY);
        }
    }
}
