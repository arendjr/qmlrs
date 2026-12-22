import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style scroll bar.  The owning view binds `size` and `position`, or a
// ScrollBar can be driven directly through those properties.
Control {
    id: root

    property int orientation: Qt.Vertical
    property real size: 0
    property real position: 0
    property bool active: false
    property bool interactive: true
    property int policy: ScrollBar.AsNeeded
    property bool hovered: mouse.containsMouse
    property bool pressed: mouse.pressed
    property real dragStartPosition: 0
    property real dragStartPointer: 0

    leftPadding: 0
    rightPadding: 0
    topPadding: 0
    bottomPadding: 0

    implicitWidth: root.orientation === Qt.Vertical ? 10 : 160
    implicitHeight: root.orientation === Qt.Vertical ? 160 : 10

    visible: root.policy !== ScrollBar.AlwaysOff && (root.policy === ScrollBar.AlwaysOn || (root.size > 0 && root.size < 1))
    opacity: root.active ? 1.0 : 0.0

    property real clampedSize: Math.max(0.0001, Math.min(1, root.size))
    property real handleLength: root.orientation === Qt.Vertical ? Math.max(20, root.height * root.clampedSize) : Math.max(20, root.width * root.clampedSize)
    property real travel: root.orientation === Qt.Vertical ? Math.max(0, root.height - root.handleLength) : Math.max(0, root.width - root.handleLength)
    property real handleRatio: root.clampedSize >= 1 ? 0 : Math.max(0, Math.min(1, root.position / Math.max(0.0001, 1 - root.clampedSize)))

    Behavior on opacity {
        NumberAnimation {
            duration: 160
            easing: Easing.OutCubic
        }
    }

    Rectangle {
        id: track
        anchors.fill: parent
        radius: root.orientation === Qt.Vertical ? root.width / 2 : root.height / 2
        color: "transparent"
    }

    Rectangle {
        id: handle
        x: root.orientation === Qt.Vertical ? (root.width - width) / 2 : root.handleRatio * root.travel
        y: root.orientation === Qt.Vertical ? root.handleRatio * root.travel : (root.height - height) / 2
        width: root.orientation === Qt.Vertical ? root.width : root.handleLength
        height: root.orientation === Qt.Vertical ? root.handleLength : root.height
        radius: root.orientation === Qt.Vertical ? width / 2 : height / 2
        color: (root.hovered || root.pressed) ? root.palette.midlight : root.palette.mid
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: root.interactive ? 1 : 0
        cursorShape: root.enabled ? 13 : 0
        onPressed: {
            root.dragStartPosition = root.position;
            root.dragStartPointer = root.orientation === Qt.Vertical ? mouseY : mouseX;
        }
        onPositionChanged: {
            if (!root.interactive || !root.enabled || !mouse.pressed)
                return;
            const pointer = root.orientation === Qt.Vertical ? mouseY : mouseX;
            const length = root.orientation === Qt.Vertical ? root.height : root.width;
            if (length <= 0)
                return;
            const maxPosition = Math.max(0, 1 - root.clampedSize);
            const next = root.dragStartPosition + (pointer - root.dragStartPointer) / length;
            root.position = Math.max(0, Math.min(maxPosition, next));
        }
    }
}
