import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style command row for Menu.
Control {
    id: root

    property string text: ""
    property bool checkable: false
    property bool checked: false
    property bool highlighted: false
    property bool hovered: mouse.containsMouse
    property bool pressed: mouse.pressed

    signal clicked
    signal triggered

    leftPadding: 8
    rightPadding: 8
    topPadding: 0
    bottomPadding: 0
    hoverEnabled: true

    implicitWidth: Math.max(160, label.implicitWidth + root.leftPadding + root.rightPadding + 24)
    implicitHeight: 28

    Rectangle {
        anchors.fill: parent
        radius: 3
        color: root.highlighted || root.hovered ? root.palette.highlight : "transparent"
    }

    Text {
        id: checkLabel
        x: root.leftPadding
        y: 0
        width: 14
        height: root.height > 0 ? root.height : root.implicitHeight
        text: root.checked ? "✓" : ""
        visible: root.checkable || root.checked
        color: root.highlighted || root.hovered ? root.palette.highlightedText : root.palette.accent
        font.pixelSize: 11
        verticalAlignment: Text.AlignVCenter
    }

    Text {
        id: label
        x: (root.checkable || root.checked) ? root.leftPadding + 18 : root.leftPadding
        y: 0
        width: parent.width - x - root.rightPadding
        height: root.height > 0 ? root.height : root.implicitHeight
        text: root.text
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        font.family: root.font.family
        font.pixelSize: root.font.pixelSize
        font.bold: root.font.bold
        font.italic: root.font.italic
        font.weight: root.font.weight
        font.letterSpacing: root.font.letterSpacing
        color: !root.enabled ? root.palette.placeholderText : (root.highlighted || root.hovered) ? root.palette.highlightedText : (root.checkable && root.checked ? root.palette.accent : root.palette.windowText)
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: root.enabled ? 13 : 0
        onClicked: {
            if (!root.enabled)
                return;
            if (root.checkable)
                root.checked = !root.checked;
            root.triggered();
            root.clicked();
        }
    }
}
