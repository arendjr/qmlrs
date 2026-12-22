import QtQuick 2.15
import QtQuick.Controls 2.15

// Horizontal or vertical value slider with optional step snapping.
Control {
    id: root

    property real from: 0
    property real to: 1
    property real value: 0
    property real stepSize: 0
    property int orientation: 1
    property bool live: true
    property bool pressed: trackMouse.pressed

    signal moved

    property real position: Math.abs(root.to - root.from) < 0.000001 ? 0 : Math.max(0, Math.min(1, (root.value - root.from) / (root.to - root.from)))

    leftPadding: 8
    rightPadding: 8
    topPadding: 8
    bottomPadding: 8

    width: implicitWidth
    height: implicitHeight
    implicitWidth: orientation === 1 ? 200 : 28
    implicitHeight: orientation === 1 ? 28 : 200

    function updateValue(mx, my, notify) {
        if (root.orientation === 1) {
            var left = track.x + handle.width / 2;
            var right = track.x + track.width - handle.width / 2;
            var ratio = (mx - left) / Math.max(1, right - left);
            ratio = Math.max(0, Math.min(1, ratio));
            var next = root.from + ratio * (root.to - root.from);
            if (root.stepSize > 0)
                next = root.from + Math.round((next - root.from) / root.stepSize) * root.stepSize;
            var lo = Math.min(root.from, root.to);
            var hi = Math.max(root.from, root.to);
            next = Math.max(lo, Math.min(hi, next));
            if (Math.abs(next - root.value) > 0.000001) {
                root.value = next;
                if (notify)
                    root.moved();
            }
        } else {
            var top = track.y + handle.height / 2;
            var bottom = track.y + track.height - handle.height / 2;
            var ratioV = 1 - (my - top) / Math.max(1, bottom - top);
            ratioV = Math.max(0, Math.min(1, ratioV));
            var nextV = root.from + ratioV * (root.to - root.from);
            if (root.stepSize > 0)
                nextV = root.from + Math.round((nextV - root.from) / root.stepSize) * root.stepSize;
            var loV = Math.min(root.from, root.to);
            var hiV = Math.max(root.from, root.to);
            nextV = Math.max(loV, Math.min(hiV, nextV));
            if (Math.abs(nextV - root.value) > 0.000001) {
                root.value = nextV;
                if (notify)
                    root.moved();
            }
        }
    }

    Rectangle {
        id: track
        x: root.orientation === 1 ? root.leftPadding : (root.width - width) / 2
        y: root.orientation === 1 ? (root.height - height) / 2 : root.topPadding
        width: root.orientation === 1 ? Math.max(0, root.width - root.leftPadding - root.rightPadding) : 6
        height: root.orientation === 1 ? 6 : Math.max(0, root.height - root.topPadding - root.bottomPadding)
        radius: 3
        color: root.palette.mid
    }

    Rectangle {
        id: fill
        x: track.x
        y: root.orientation === 1 ? track.y : track.y + track.height * (1 - root.position)
        width: root.orientation === 1 ? track.width * root.position : track.width
        height: root.orientation === 1 ? track.height : track.height * root.position
        radius: 3
        color: root.enabled ? root.palette.highlight : root.palette.midlight
    }

    Rectangle {
        id: handle
        width: 18
        height: 18
        radius: 9
        x: root.orientation === 1 ? track.x + (track.width - width) * root.position : (root.width - width) / 2
        y: root.orientation === 1 ? (root.height - height) / 2 : track.y + (track.height - height) * (1 - root.position)
        color: root.palette.base
        border.width: 1
        border.color: root.pressed || root.activeFocus ? root.palette.accent : root.palette.mid
    }

    MouseArea {
        id: trackMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onPressed: {
            if (!root.enabled)
                return;
            root.updateValue(mouseX, mouseY, root.live);
        }
        onPositionChanged: {
            if (!root.enabled || !pressed)
                return;
            root.updateValue(mouseX, mouseY, root.live);
        }
        onReleased: {
            if (!root.enabled)
                return;
            if (!root.live)
                root.moved();
        }
    }
}
