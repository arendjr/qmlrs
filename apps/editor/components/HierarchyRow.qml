import QtQuick 2.15
import QtQuick.Controls 2.15
import "Theme.js" as Theme

Rectangle {
    id: root

    property var row: null
    property int indentation: 14
    property int selectedIndex: -1
    property var palette: Theme.dark

    // Keep the row state in derived properties rather than helper functions so
    // bindings do not perform nested JavaScript calls during selection updates.
    property bool hasRow: root.row !== null && root.row !== undefined
    property int rowIndex: root.hasRow ? Number(root.row.index) : -1
    property int rowDepth: root.hasRow ? Number(root.row.depth) : 0
    property bool rowHasChildren: root.hasRow && root.row.hasChildren === true
    property bool rowExpanded: root.hasRow && root.row.expanded === true
    property string rowType: root.hasRow ? String(root.row.type) : ""
    property string rowLabel: root.hasRow ? String(root.row.label) : ""
    property bool rowSelected: root.hasRow && root.row.index === root.selectedIndex
    property bool rowEditable: root.hasRow && root.row.editable === true
    property bool rowVisible: !root.hasRow || root.row.visible !== false
    property color rowTypeColor: root.rowType === "Rectangle" ? root.palette.accent : (root.rowType === "Text" || root.rowType === "TextInput" || root.rowType === "TextEdit" ? root.palette.green : (root.rowType === "MouseArea" ? root.palette.yellow : (root.rowType === "Image" ? root.palette.purple : (root.rowType === "Row" || root.rowType === "Column" || root.rowType === "Grid" || root.rowType === "ListView" ? root.palette.accent : root.palette.muted))))

    signal clicked(int objectIndex)
    signal toggled(int objectIndex)
    signal hovered(int objectIndex)
    signal hoverExited(int objectIndex)

    height: root.hasRow ? 26 : 0
    radius: 4
    color: root.rowSelected ? root.palette.selection : (rowMouse.containsMouse ? root.palette.hover : "#00000000")
    opacity: root.rowVisible ? 1 : 0.45

    MouseArea {
        id: rowMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: 13
        onEntered: {
            if (root.hasRow)
                root.hovered(root.rowIndex);
        }
        onExited: {
            if (root.hasRow)
                root.hoverExited(root.rowIndex);
        }
        onClicked: {
            if (root.hasRow)
                root.clicked(root.rowIndex);
        }
    }

    Text {
        x: 6 + root.rowDepth * root.indentation
        y: 0
        width: 14
        height: 26
        text: root.rowHasChildren ? (root.rowExpanded ? "▾" : "▸") : "·"
        color: root.rowSelected ? root.palette.selectionMuted : (root.rowHasChildren ? root.palette.muted : root.palette.faint)
        font.pixelSize: 9
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
    }

    MouseArea {
        x: 6 + root.rowDepth * root.indentation
        y: 0
        width: 14
        height: 26
        cursorShape: 13
        onClicked: {
            if (root.hasRow && root.rowHasChildren)
                root.toggled(root.rowIndex);
        }
    }

    Rectangle {
        x: 22 + root.rowDepth * root.indentation
        y: 5
        width: 16
        height: 16
        radius: 3
        color: root.palette.panelAlt
        border.width: 1
        border.color: root.rowTypeColor

        Text {
            anchors.centerIn: parent
            text: root.rowType.length > 0 ? root.rowType.substring(0, 1) : "?"
            color: root.rowTypeColor
            font.pixelSize: 8
            font.bold: true
        }
    }

    Text {
        x: 44 + root.rowDepth * root.indentation
        y: 0
        width: parent.width - x - 8
        height: 26
        text: root.rowLabel
        color: root.rowSelected ? root.palette.selectionText : (root.rowEditable ? root.palette.text : root.palette.muted)
        font.pixelSize: 10
        font.bold: root.rowSelected
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
}
