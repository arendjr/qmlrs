import QtQuick 2.15
import QtQuick.Controls 2.15

// Circular push button for compact icon or symbol actions.
Control {
    id: root

    property string text: ""
    property bool checkable: false
    property bool checked: false
    property bool flat: false
    property bool highlighted: false
    property bool hovered: mouse.containsMouse
    property bool pressed: mouse.pressed
    property bool down: root.pressed || root.checked

    signal clicked
    signal toggled
    signal canceled

    leftPadding: 4
    rightPadding: 4
    topPadding: 4
    bottomPadding: 4
    hoverEnabled: true

    implicitWidth: 40
    implicitHeight: 40

    Rectangle {
        id: background
        anchors.fill: parent
        radius: Math.min(width, height) / 2
        border.width: root.flat ? 0 : 1
        border.color: root.activeFocus ? root.palette.accent : root.palette.mid
        color: !root.enabled ? root.palette.button
             : root.down ? root.palette.mid
             : (root.checked || root.highlighted) ? root.palette.highlight
             : root.hovered ? root.palette.midlight
             : (root.flat ? "transparent" : root.palette.button)
    }

    Text {
        id: label
        anchors.fill: parent
        anchors.leftMargin: root.leftPadding
        anchors.rightMargin: root.rightPadding
        anchors.topMargin: root.topPadding
        anchors.bottomMargin: root.bottomPadding
        text: root.text
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        font.family: root.font.family
        font.pixelSize: root.font.pixelSize
        font.bold: root.font.bold
        font.italic: root.font.italic
        font.weight: root.font.weight
        font.letterSpacing: root.font.letterSpacing
        color: !root.enabled ? root.palette.placeholderText
             : ((root.checked || root.highlighted) && !root.down) ? root.palette.highlightedText
             : root.palette.buttonText
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: {
            if (!root.enabled)
                return;
            if (root.checkable) {
                root.checked = !root.checked;
                root.toggled();
            }
            root.clicked();
        }
    }
}
