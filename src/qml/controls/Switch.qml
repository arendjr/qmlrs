import QtQuick 2.15
import QtQuick.Controls 2.15

// On/off switch with an animated-looking sliding knob state.
Control {
    id: root

    property string text: ""
    property bool checkable: true
    property bool checked: false
    property real position: root.checked ? 1 : 0
    property bool hovered: mouse.containsMouse
    property bool pressed: mouse.pressed

    signal clicked
    signal toggled

    leftPadding: 4
    rightPadding: 4
    topPadding: 4
    bottomPadding: 4
    spacing: 8
    hoverEnabled: true

    implicitWidth: track.width + root.spacing + label.implicitWidth + root.leftPadding + root.rightPadding
    implicitHeight: Math.max(track.height, label.implicitHeight) + root.topPadding + root.bottomPadding

    Rectangle {
        id: track
        x: root.leftPadding
        anchors.verticalCenter: parent.verticalCenter
        width: 42
        height: 24
        radius: 12
        border.width: 1
        border.color: root.activeFocus ? root.palette.accent : root.palette.mid
        color: !root.enabled ? root.palette.button
             : root.checked ? root.palette.highlight
             : root.palette.mid

        Rectangle {
            id: knob
            width: 18
            height: 18
            radius: 9
            y: (track.height - height) / 2
            x: 3 + (track.width - width - 6) * root.position
            color: root.palette.base
            border.width: 1
            border.color: root.palette.mid
        }
    }

    Text {
        id: label
        anchors.left: track.right
        anchors.leftMargin: root.spacing
        anchors.right: parent.right
        anchors.rightMargin: root.rightPadding
        anchors.verticalCenter: parent.verticalCenter
        text: root.text
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        font.family: root.font.family
        font.pixelSize: root.font.pixelSize
        font.bold: root.font.bold
        font.italic: root.font.italic
        font.weight: root.font.weight
        font.letterSpacing: root.font.letterSpacing
        color: root.enabled ? root.palette.windowText : root.palette.placeholderText
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: {
            if (!root.enabled || !root.checkable)
                return;
            root.checked = !root.checked;
            root.toggled();
            root.clicked();
        }
    }
}
