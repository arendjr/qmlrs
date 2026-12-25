import QtQuick 2.15
import QtQuick.Controls 2.15
import "Theme.js" as Theme

Control {
    id: root

    property var row: null
    property var palette: Theme.dark
    property bool pickerOpen: false
    property var swatches: ["#ffffff", "#e5e7eb", "#a3aab5", "#6b7280", "#313a46", "#111827", "#000000", "#00000000", "#4c8dd8", "#3b82f6", "#2563eb", "#57d39b", "#10b981", "#059669", "#c79bff", "#8b5cf6", "#f4c76b", "#f59e0b", "#d97706", "#e06c75", "#ef4444", "#dc2626", "#f472b6", "#db2777"]

    // Derived properties avoid nested helper-function calls in bindings, which
    // keeps live property updates fast even on large selections.
    property bool hasRow: root.row !== null && root.row !== undefined
    property string kind: root.hasRow ? String(root.row.kind) : "string"
    property bool editable: root.hasRow && root.row.editable === true
    property string valueText: root.hasRow ? String(root.row.value) : ""
    property string rowName: root.hasRow ? String(root.row.name) : ""
    property bool custom: root.hasRow && root.row.custom === true
    property bool defaultEditable: root.hasRow && root.row.defaultEditable === true
    property string defaultValueText: root.hasRow && root.row.default !== undefined && root.row.default !== null ? String(root.row.default) : ""

    signal edited(string value)
    signal defaultRequested(string value)

    function reload() {
        if (!input.activeFocus)
            input.text = root.valueText;
    }

    function stepValue(delta) {
        if (!root.editable || root.kind !== "number" || input.text.trim().length === 0)
            return;
        const current = Number(input.text);
        const next = current + delta;
        if (next !== next || next === Infinity || next === -Infinity)
            return;
        input.text = String(next);
        root.edited(input.text);
    }

    Component.onCompleted: root.reload()
    onRowChanged: {
        root.pickerOpen = false;
        root.reload();
    }

    height: root.hasRow ? (root.custom ? 54 : 30) + (root.pickerOpen && root.kind === "color" && root.editable ? 74 : 0) : 0
    clip: true

    Rectangle {
        anchors.fill: parent
        radius: 5
        color: input.activeFocus || root.pickerOpen ? root.palette.panelRaised : "#00000000"
        border.width: 1
        border.color: input.activeFocus || root.pickerOpen ? root.palette.accent : "#00000000"
    }

    Text {
        x: 8
        y: 0
        width: 94
        height: 30
        text: root.rowName
        color: root.palette.muted
        font.pixelSize: 10
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    Rectangle {
        x: 104
        y: 6
        width: 18
        height: 18
        radius: 4
        color: root.kind === "color" ? root.valueText : "#00000000"
        border.width: 1
        border.color: root.palette.border
        visible: root.kind === "color"

        MouseArea {
            anchors.fill: parent
            enabled: root.editable
            cursorShape: 13
            onClicked: root.pickerOpen = !root.pickerOpen
        }
    }

    TextField {
        id: input
        x: root.kind === "color" ? 128 : 106
        y: 0
        width: parent.width - x - (root.kind === "color" ? 34 : 32)
        height: 30
        leftPadding: 4
        rightPadding: 4
        topPadding: 0
        bottomPadding: 0
        readOnly: !root.editable
        palette: root.palette
        font.pixelSize: 11
        font.family: root.kind === "number" || root.kind === "color" || root.kind === "anchor" ? "monospace" : "sans-serif"
        verticalAlignment: Text.AlignVCenter
        selectByMouse: true
        onAccepted: root.edited(input.text)
    }

    Text {
        anchors.right: parent.right
        anchors.rightMargin: 8
        y: 0
        height: 30
        text: root.kind === "color" && root.editable ? "▾" : (root.editable ? "↵" : "·")
        color: root.palette.faint
        font.pixelSize: 11
        verticalAlignment: Text.AlignVCenter
        visible: !input.activeFocus
    }

    Shortcut {
        sequence: "Up"
        enabled: input.activeFocus && root.editable && root.kind === "number"
        onActivated: root.stepValue(1)
    }

    Shortcut {
        sequence: "Down"
        enabled: input.activeFocus && root.editable && root.kind === "number"
        onActivated: root.stepValue(-1)
    }

    MouseArea {
        x: parent.width - 30
        y: 0
        width: 30
        height: 30
        visible: root.kind === "color" && root.editable
        cursorShape: 13
        onClicked: root.pickerOpen = !root.pickerOpen
    }

    Text {
        x: 8
        y: 31
        width: parent.width - 104
        height: 21
        text: root.custom ? "Default: " + root.defaultValueText : ""
        color: root.palette.faint
        font.pixelSize: 9
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
        visible: root.custom
    }

    ToolButton {
        id: setDefaultButton
        x: parent.width - 92
        y: 31
        width: 84
        height: 21
        text: root.custom ? "Set default" : ""
        visible: root.custom
        enabled: root.defaultEditable && root.editable
        autoRaise: true
        font.pixelSize: 9
        palette: root.palette
        onClicked: root.defaultRequested(input.text)
    }

    Rectangle {
        x: 1
        y: root.custom ? 55 : 31
        width: parent.width - 2
        height: 72
        visible: root.pickerOpen && root.kind === "color" && root.editable
        color: root.palette.panel

        Grid {
            x: 7
            y: 6
            columns: 8
            spacing: 4

            Repeater {
                model: root.pickerOpen && root.kind === "color" && root.editable ? root.swatches : []

                delegate: Rectangle {
                    width: 18
                    height: 18
                    radius: 3
                    color: modelData
                    border.width: 1
                    border.color: root.valueText === modelData ? root.palette.accent : root.palette.border

                    MouseArea {
                        anchors.fill: parent
                        cursorShape: 13
                        onClicked: {
                            root.pickerOpen = false;
                            root.edited(modelData);
                        }
                    }
                }
            }
        }
    }
}
