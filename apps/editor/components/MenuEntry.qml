import QtQuick 2.15
import "Theme.js" as Theme

// A single command row inside a drop-down menu.  Rows are described by the
// `row` object: { label, action, checked, enabled, separator }.
Item {
    id: root

    property var row: null
    property var palette: Theme.dark
    property bool checked: false
    property string shortcutLabel: root.row !== null && root.row !== undefined && root.row.shortcut !== undefined && root.row.shortcut !== null ? String(root.row.shortcut) : ""

    signal triggered

    function isSeparator() {
        return root.row !== null && root.row !== undefined && root.row.separator === true;
    }

    function isChecked() {
        return root.checked || (root.row !== null && root.row !== undefined && root.row.checked === true);
    }

    function isEnabled() {
        return root.row === null || root.row === undefined || root.row.enabled !== false;
    }

    width: parent ? parent.width : 0
    height: root.isSeparator() ? 9 : 28

    Rectangle {
        visible: root.isSeparator()
        x: 8
        y: 4
        width: parent.width - 16
        height: 1
        color: root.palette.border
    }

    Rectangle {
        visible: !root.isSeparator()
        anchors.fill: parent
        radius: 3
        color: mouse.containsMouse && root.isEnabled() ? root.palette.selection : "#00000000"
    }

    Text {
        x: 9
        y: 0
        width: 12
        height: 12
        visible: root.isChecked() && !root.isSeparator()
        text: "✓"
        color: mouse.containsMouse ? root.palette.selectionText : root.palette.accent
        font.pixelSize: 11
        verticalAlignment: Text.AlignVCenter
        anchors.verticalCenter: parent
    }

    Text {
        x: 28
        y: 0
        width: parent.width - 40 - (root.shortcutLabel.length > 0 ? 78 : 0)
        height: 28
        visible: !root.isSeparator()
        text: root.row !== null && root.row !== undefined ? root.row.label : ""
        color: !root.isEnabled() ? root.palette.faint : (mouse.containsMouse ? root.palette.selectionText : root.palette.text)
        font.pixelSize: 11
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    Text {
        anchors.right: parent.right
        anchors.rightMargin: 10
        y: 0
        width: 70
        height: 28
        visible: !root.isSeparator() && root.shortcutLabel.length > 0
        text: root.shortcutLabel
        color: mouse.containsMouse ? root.palette.selectionText : root.palette.faint
        font.pixelSize: 10
        horizontalAlignment: Text.AlignRight
        verticalAlignment: Text.AlignVCenter
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        enabled: !root.isSeparator() && root.isEnabled()
        hoverEnabled: true
        cursorShape: 13
        onClicked: {
            if (root.row !== null && root.row !== undefined)
                root.triggered();
        }
    }
}
