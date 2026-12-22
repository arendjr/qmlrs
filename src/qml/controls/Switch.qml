import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style switch with a sliding thumb.
Control {
    id: root

    property string text: ""
    property bool checkable: true
    property bool checked: false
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

    implicitWidth: indicator.width + root.spacing + label.implicitWidth + root.leftPadding + root.rightPadding
    implicitHeight: Math.max(indicator.height, label.implicitHeight) + root.topPadding + root.bottomPadding

    Rectangle {
        id: indicator
        x: root.leftPadding
        anchors.verticalCenter: parent.verticalCenter
        width: 36
        height: 18
        radius: 9
        border.width: 1
        border.color: root.activeFocus ? root.palette.accent : root.palette.mid
        color: !root.enabled ? root.palette.button : root.checked ? root.palette.highlight : root.palette.base

        Rectangle {
            width: 14
            height: 14
            radius: 7
            anchors.verticalCenter: parent.verticalCenter
            x: root.checked ? parent.width - width - 2 : 2
            color: root.checked ? root.palette.highlightedText : root.palette.buttonText

            Behavior on x {
                NumberAnimation {
                    duration: 110
                    easing: Easing.OutCubic
                }
            }
        }
    }

    Text {
        id: label
        anchors.left: indicator.right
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
        cursorShape: root.enabled ? 13 : 0
        onClicked: {
            if (!root.enabled || !root.checkable)
                return;
            root.checked = !root.checked;
            root.toggled();
            root.clicked();
        }
    }
}
