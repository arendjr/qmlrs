import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style radio button with a circular indicator and label.
Control {
    id: root

    property string text: ""
    property bool checkable: true
    property bool checked: false
    property bool autoExclusive: true
    property bool hovered: mouse.containsMouse
    property bool pressed: mouse.pressed

    signal clicked
    signal toggled

    leftPadding: 4
    rightPadding: 4
    topPadding: 4
    bottomPadding: 4
    spacing: 6
    hoverEnabled: true

    implicitWidth: indicator.width + root.spacing + label.implicitWidth + root.leftPadding + root.rightPadding
    implicitHeight: Math.max(indicator.height, label.implicitHeight) + root.topPadding + root.bottomPadding

    Rectangle {
        id: indicator
        x: root.leftPadding
        anchors.verticalCenter: parent.verticalCenter
        width: 18
        height: 18
        radius: 9
        border.width: 1
        border.color: root.activeFocus ? root.palette.accent : root.palette.mid
        color: !root.enabled ? root.palette.button : root.checked ? root.palette.highlight : root.palette.base

        Rectangle {
            anchors.centerIn: parent
            width: 8
            height: 8
            radius: 4
            color: root.palette.highlightedText
            visible: root.checked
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
            const previous = root.checked;
            if (root.autoExclusive) {
                if (root.parent) {
                    const siblings = root.parent.children;
                    for (let index = 0; index < siblings.length; index += 1) {
                        const sibling = siblings[index];
                        if (sibling && sibling !== root && sibling.autoExclusive === true && sibling.checked === true) {
                            sibling.checked = false;
                            if (sibling.toggled)
                                sibling.toggled();
                        }
                    }
                }
                root.checked = true;
            } else {
                root.checked = !root.checked;
            }
            if (root.checked !== previous)
                root.toggled();
            root.clicked();
        }
    }
}
