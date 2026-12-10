import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 960
    height: 640
    visible: true
    title: "qmlrs — Transformed Text & Selection"
    color: "#080d1a"

    FpsCounter {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 22
    }

    Text {
        x: 48
        y: 30
        text: "Transformed text & selection"
        color: "#f4f7ff"
        font.pixelSize: 30
        font.bold: true
    }
    Text {
        x: 48
        y: 70
        text: "Glyph quads follow rotation and scale, including inherited container transforms"
        color: "#6879a3"
        font.pixelSize: 14
    }

    Rectangle {
        x: 48
        y: 112
        width: 272
        height: 196
        radius: 22
        color: "#10192f"
        border.width: 1
        border.color: "#233252"

        Text {
            id: directText
            anchors.centerIn: parent
            text: "GLYPHS"
            color: "#79a8ff"
            font.pixelSize: 42
            font.bold: true
            rotation: -14
            scale: 1.12
        }

        NumberAnimation {
            target: directText
            property: "rotation"
            from: -14
            to: 14
            duration: 2200
            loops: Animation.Infinite
            easing: Easing.InOutSine
            running: true
        }
    }
    Text {
        x: 48
        y: 318
        text: "Text { rotation; scale }"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Rectangle {
        id: tiltedCard
        x: 356
        y: 112
        width: 272
        height: 196
        radius: 22
        color: "#152c2b"
        border.width: 1
        border.color: "#2c5b51"
        rotation: 6

        Text {
            anchors.centerIn: parent
            text: "inherited transform"
            color: "#3ddc97"
            font.pixelSize: 26
            font.bold: true
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 22
            text: "rotated container → rotated glyphs"
            color: "#589e83"
            font.pixelSize: 12
        }

        NumberAnimation {
            target: tiltedCard
            property: "rotation"
            from: 6
            to: -6
            duration: 2800
            loops: Animation.Infinite
            easing: Easing.InOutSine
            running: true
        }
    }
    Text {
        x: 356
        y: 318
        text: "Rectangle { rotation; Text { … } }"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Rectangle {
        x: 664
        y: 112
        width: 248
        height: 196
        radius: 22
        color: "#241b34"
        border.width: 1
        border.color: "#4a3566"

        Text {
            anchors.centerIn: parent
            text: "SCALED"
            color: "#d58cff"
            font.pixelSize: 40
            font.bold: true
            transform: [
                Scale {
                    id: textScale
                    xScale: 0.8
                    yScale: 0.8
                    origin.x: 70
                    origin.y: 24
                }
            ]
        }

        SequentialAnimation {
            running: true
            loops: Animation.Infinite
            NumberAnimation {
                target: textScale
                property: "xScale"
                from: 0.8
                to: 1.2
                duration: 900
                easing: Easing.InOutQuad
            }
            NumberAnimation {
                target: textScale
                property: "xScale"
                from: 1.2
                to: 0.8
                duration: 900
                easing: Easing.InOutQuad
            }
            NumberAnimation {
                target: textScale
                property: "yScale"
                from: 0.8
                to: 1.2
                duration: 900
                easing: Easing.InOutQuad
            }
            NumberAnimation {
                target: textScale
                property: "yScale"
                from: 1.2
                to: 0.8
                duration: 900
                easing: Easing.InOutQuad
            }
        }
    }
    Text {
        x: 664
        y: 318
        text: "Text { transform: [ Scale ] }"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Rectangle {
        x: 48
        y: 358
        width: 864
        height: 250
        radius: 22
        color: "#0e1628"
        border.width: 1
        border.color: "#233252"

        Text {
            x: 28
            y: 20
            text: "Caret & selection"
            color: "#f4f7ff"
            font.pixelSize: 22
            font.bold: true
        }
        Text {
            x: 28
            y: 52
            text: "Click to place the caret · drag to select · Shift+Arrow extends · Ctrl+A selects all"
            color: "#6879a3"
            font.pixelSize: 13
        }

        Rectangle {
            x: 28
            y: 86
            width: 790
            height: 52
            radius: 12
            color: "#131c34"
            border.width: 1
            border.color: selectionInput.activeFocus ? "#5d84df" : "#263354"

            TextInput {
                id: selectionInput
                anchors.fill: parent
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                text: "Select me with the mouse, or use Shift+Arrow and Ctrl+A"
                color: "#eef3ff"
                font.pixelSize: 17
                selectionColor: "#5579d9"
                verticalAlignment: Text.AlignVCenter
            }
        }

        Text {
            x: 28
            y: 158
            text: selectionInput.selectionStart >= 0 ? "selectedText: \"" + selectionInput.selectedText + "\"" : "cursorPosition: " + selectionInput.cursorPosition
            color: "#8fa2cc"
            font.pixelSize: 14
        }
        Text {
            x: 28
            y: 184
            text: "selectionStart: " + selectionInput.selectionStart + "   selectionEnd: " + selectionInput.selectionEnd
            color: "#5c6c95"
            font.pixelSize: 13
        }

        Text {
            x: 28
            y: 216
            text: "Caret positions follow shaped glyph advances, not fixed-width estimates"
            color: "#46557c"
            font.pixelSize: 12
        }
    }
}
