import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style tab button managed by TabBar.
Control {
    id: root

    property string text: ""
    property bool checkable: true
    property bool checked: root.tabBar !== null && root.tabBar.currentIndex === root.index
    property int index: 0
    property var tabBar: null
    property bool hovered: mouse.containsMouse
    property bool pressed: mouse.pressed

    signal clicked
    signal toggled

    leftPadding: 12
    rightPadding: 12
    topPadding: 6
    bottomPadding: 6
    hoverEnabled: true

    implicitWidth: Math.max(80, label.implicitWidth + root.leftPadding + root.rightPadding)
    implicitHeight: Math.max(36, label.implicitHeight + root.topPadding + root.bottomPadding)

    Rectangle {
        anchors.fill: parent
        color: root.checked ? root.palette.window : root.hovered ? root.palette.midlight : "transparent"
    }

    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 2
        color: root.palette.accent
        visible: root.checked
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
        font.bold: root.checked
        font.italic: root.font.italic
        font.weight: root.font.weight
        font.letterSpacing: root.font.letterSpacing
        color: root.enabled ? (root.checked ? root.palette.windowText : root.palette.placeholderText) : root.palette.placeholderText
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.enabled ? 13 : 0
        onClicked: {
            if (!root.enabled)
                return;
            if (root.tabBar !== null) {
                root.tabBar.activateTab(root.index);
            } else if (root.checkable) {
                root.checked = !root.checked;
                root.toggled();
            }
            root.clicked();
        }
    }
}
