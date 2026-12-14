import QtQuick 2.15
import "Theme.js" as Theme

Item {
    id: root

    property var palette: Theme.dark
    property var presets: [
        {
            mode: "fill",
            label: "⬚",
            hint: "Fill parent"
        },
        {
            mode: "center",
            label: "◎",
            hint: "Center in parent"
        },
        {
            mode: "left",
            label: "⇤",
            hint: "Anchor left"
        },
        {
            mode: "right",
            label: "⇥",
            hint: "Anchor right"
        },
        {
            mode: "top",
            label: "⇧",
            hint: "Anchor top"
        },
        {
            mode: "bottom",
            label: "⇩",
            hint: "Anchor bottom"
        },
        {
            mode: "horizontal",
            label: "↔",
            hint: "Center horizontally"
        },
        {
            mode: "vertical",
            label: "↕",
            hint: "Center vertically"
        },
        {
            mode: "clear",
            label: "×",
            hint: "Clear anchors"
        }
    ]

    signal presetSelected(string mode)

    Text {
        x: 2
        y: 0
        width: parent.width - 4
        height: 12
        text: "ANCHORS"
        color: root.palette.muted
        font.pixelSize: 8
        font.bold: true
        font.letterSpacing: 1.1
    }

    Grid {
        id: grid
        x: 0
        y: 15
        width: parent.width
        columns: 9
        columnSpacing: 3
        rowSpacing: 3

        Repeater {
            model: root.presets

            delegate: Rectangle {
                width: (grid.width - 24) / 9
                height: 22
                radius: 4
                color: mouse.containsMouse ? root.palette.hover : root.palette.panelAlt
                border.width: 1
                border.color: mouse.containsMouse ? root.palette.accent : root.palette.border

                Text {
                    anchors.centerIn: parent
                    text: modelData.label
                    color: modelData.mode === "clear" ? root.palette.red : root.palette.text
                    font.pixelSize: 11
                    font.bold: true
                }

                MouseArea {
                    id: mouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: 13
                    onClicked: root.presetSelected(modelData.mode)
                }
            }
        }
    }
}
