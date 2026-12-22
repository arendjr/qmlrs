import QtQuick 2.15
import QtQuick.Controls 2.15
import "Theme.js" as Theme

Control {
    id: root

    property string name: ""
    property string kind: "rectangle"
    property string hint: "Item"
    property var palette: Theme.dark

    signal clicked

    height: 88
    hoverEnabled: true

    Rectangle {
        anchors.fill: parent
        radius: 7
        color: mouse.containsMouse ? root.palette.hover : root.palette.panelAlt
        border.width: 1
        border.color: mouse.containsMouse ? root.palette.accent : root.palette.border

        Behavior on color {
            ColorAnimation {
                duration: 110
            }
        }
    }

    Rectangle {
        id: preview
        x: 8
        y: 8
        width: parent.width - 16
        height: 46
        radius: 5
        color: root.palette.editor
        border.width: 1
        border.color: root.palette.border
        clip: true

        Rectangle {
            visible: root.kind === "rectangle"
            anchors.centerIn: parent
            width: 42
            height: 26
            radius: 5
            color: root.palette.accent
            border.width: 1
            border.color: root.palette.accentHover
        }

        Text {
            visible: root.kind === "text"
            anchors.centerIn: parent
            text: "Aa"
            color: root.palette.text
            font.pixelSize: 21
            font.bold: true
        }

        Text {
            visible: root.kind === "image"
            anchors.centerIn: parent
            text: "▧"
            color: root.palette.green
            font.pixelSize: 24
        }

        Row {
            visible: root.kind === "row"
            anchors.centerIn: parent
            spacing: 4
            height: 22

            Rectangle {
                width: 12
                height: 22
                radius: 3
                color: root.palette.accent
            }
            Rectangle {
                width: 12
                height: 22
                radius: 3
                color: root.palette.green
            }
            Rectangle {
                width: 12
                height: 22
                radius: 3
                color: root.palette.purple
            }
        }

        Rectangle {
            visible: root.kind === "mouseArea"
            anchors.centerIn: parent
            width: 46
            height: 26
            radius: 4
            color: "#00000000"
            border.width: 1
            border.color: root.palette.yellow

            Text {
                x: 20
                y: 8
                text: "↖"
                color: root.palette.yellow
                font.pixelSize: 13
            }
        }

        Text {
            visible: root.kind === "timer"
            anchors.centerIn: parent
            text: "◷"
            color: root.palette.yellow
            font.pixelSize: 26
        }

        Row {
            visible: root.kind === "behavior"
            anchors.centerIn: parent
            spacing: 4
            height: 26

            Rectangle {
                width: 6
                height: 10
                y: 0
                radius: 3
                color: root.palette.purple
            }
            Rectangle {
                width: 6
                height: 18
                y: 0
                radius: 3
                color: root.palette.accent
            }
            Rectangle {
                width: 6
                height: 26
                y: 0
                radius: 3
                color: root.palette.green
            }
        }

        Text {
            visible: root.kind === "animation"
            anchors.centerIn: parent
            text: "▶"
            color: root.palette.red
            font.pixelSize: 22
        }

        Rectangle {
            visible: root.kind === "gradient"
            anchors.centerIn: parent
            width: 46
            height: 26
            radius: 4
            gradient: Gradient {
                GradientStop {
                    position: 0.0
                    color: root.palette.accent
                }
                GradientStop {
                    position: 1.0
                    color: root.palette.purple
                }
            }
        }

        Text {
            visible: root.kind === "state"
            anchors.centerIn: parent
            text: "S"
            color: root.palette.purple
            font.pixelSize: 22
            font.bold: true
        }
    }

    Text {
        x: 10
        y: 59
        width: parent.width - 20
        height: 14
        text: root.name
        color: root.palette.text
        font.pixelSize: 10
        font.bold: true
        elide: Text.ElideRight
    }

    Text {
        x: 10
        y: 72
        width: parent.width - 20
        height: 12
        text: root.hint
        color: root.palette.faint
        font.pixelSize: 8
        elide: Text.ElideRight
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: 13
        onClicked: root.clicked()
    }
}
