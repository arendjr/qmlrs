import QtQuick 2.15
import QtQuick.Controls 2.15

// Exclusive selection control backed by the same Control palette/font API.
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

    onClicked: {
        if (!root.enabled || !root.checkable)
            return;
        if (root.autoExclusive && root.parent) {
            var siblings = root.parent.children;
            for (var i = 0; i < siblings.length; ++i) {
                var sibling = siblings[i];
                if (sibling !== root && sibling.autoExclusive === true && sibling.checked === true)
                    sibling.checked = false;
            }
        }
        if (!root.checked) {
            root.checked = true;
            root.toggled();
        }
    }

    Rectangle {
        id: indicator
        x: root.leftPadding
        anchors.verticalCenter: parent.verticalCenter
        width: 18
        height: 18
        radius: 9
        border.width: 1
        border.color: root.activeFocus ? root.palette.accent : root.palette.mid
        color: !root.enabled ? root.palette.button
             : root.checked ? root.palette.highlight
             : root.palette.base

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
        cursorShape: root.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.clicked()
    }
}
