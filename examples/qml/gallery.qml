import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 900
    height: 680
    visible: true
    title: "qmlrs — QtQuick gallery"
    color: "#0a1020"

    Column {
        anchors.fill: parent
        anchors.margins: 40
        spacing: 24

        Row {
            width: parent.width
            spacing: 22

            Image {
                width: 112
                height: 112
                source: "assets/qmlrs-logo.png"
                fillMode: Image.PreserveAspectFit
                smooth: true
            }

            Column {
                width: parent.width - 140
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                Text {
                    text: "QtQuick, rendered by wgpu"
                    color: "#f4f7ff"
                    font.pixelSize: 32
                    font.bold: true
                }
                Text {
                    width: parent.width
                    text: "Rounded rectangles, borders, image decoding, text shaping, anchors, layouts, hover states and z-order all come from the QML runtime."
                    color: "#8493b8"
                    font.pixelSize: 14
                    wrapMode: Text.WordWrap
                }
            }
        }

        Rectangle {
            width: parent.width
            height: 1
            color: "#202b4a"
        }

        Text {
            text: "Composable layout"
            color: "#c9d6ff"
            font.pixelSize: 18
            font.bold: true
        }

        Row {
            id: cards
            width: parent.width
            spacing: 18

            Rectangle {
                width: (cards.width - 36) / 3
                height: 180
                radius: 16
                color: hoverOne.containsMouse ? Qt.rgba(0.16, 0.23, 0.42, 1) : "#121b32"
                border.width: 1
                border.color: hoverOne.containsMouse ? "#5a7fd4" : "#253152"

                Column {
                    anchors.fill: parent
                    anchors.margins: 22
                    spacing: 10
                    Text {
                        text: "01"
                        color: "#5a7fd4"
                        font.pixelSize: 13
                        font.bold: true
                    }
                    Text {
                        text: "Anchors"
                        color: "#eef3ff"
                        font.pixelSize: 21
                        font.bold: true
                    }
                    Text {
                        width: parent.width
                        text: "Center, fill, stretch and margin-aware anchoring."
                        color: "#7c8ab0"
                        font.pixelSize: 13
                        wrapMode: Text.WordWrap
                    }
                }
                MouseArea {
                    id: hoverOne
                    anchors.fill: parent
                    hoverEnabled: true
                }
            }

            Rectangle {
                width: (cards.width - 36) / 3
                height: 180
                radius: 16
                color: hoverTwo.containsMouse ? "#152c2b" : "#121b32"
                border.width: 1
                border.color: hoverTwo.containsMouse ? "#3ddc97" : "#253152"

                Column {
                    anchors.fill: parent
                    anchors.margins: 22
                    spacing: 10
                    Text {
                        text: "02"
                        color: "#3ddc97"
                        font.pixelSize: 13
                        font.bold: true
                    }
                    Text {
                        text: "Models"
                        color: "#eef3ff"
                        font.pixelSize: 21
                        font.bold: true
                    }
                    Text {
                        width: parent.width
                        text: "ListModel and Rust ListModel views with roles."
                        color: "#7c8ab0"
                        font.pixelSize: 13
                        wrapMode: Text.WordWrap
                    }
                }
                MouseArea {
                    id: hoverTwo
                    anchors.fill: parent
                    hoverEnabled: true
                }
            }

            Rectangle {
                width: (cards.width - 36) / 3
                height: 180
                radius: 16
                color: hoverThree.containsMouse ? "#2c2138" : "#121b32"
                border.width: 1
                border.color: hoverThree.containsMouse ? "#d58cff" : "#253152"

                Column {
                    anchors.fill: parent
                    anchors.margins: 22
                    spacing: 10
                    Text {
                        text: "03"
                        color: "#d58cff"
                        font.pixelSize: 13
                        font.bold: true
                    }
                    Text {
                        text: "JavaScript"
                        color: "#eef3ff"
                        font.pixelSize: 21
                        font.bold: true
                    }
                    Text {
                        width: parent.width
                        text: "Reactive Boa bindings for every QML expression."
                        color: "#7c8ab0"
                        font.pixelSize: 13
                        wrapMode: Text.WordWrap
                    }
                }
                MouseArea {
                    id: hoverThree
                    anchors.fill: parent
                    hoverEnabled: true
                }
            }
        }

        Grid {
            width: parent.width
            columns: 4
            spacing: 12

            Repeater {
                model: 8
                delegate: Rectangle {
                    width: (window.width - 116) / 4
                    height: 54
                    radius: 10
                    color: index % 2 === 0 ? "#131d36" : "#10182d"
                    border.width: 1
                    border.color: "#233054"
                    Text {
                        text: "cell " + index
                        color: "#91a1c9"
                        font.pixelSize: 13
                        anchors.centerIn: parent
                    }
                }
            }
        }

        Rectangle {
            width: parent.width
            height: 72
            radius: 14
            color: "#0f172c"
            border.width: 1
            border.color: "#263354"

            Text {
                anchors.centerIn: parent
                text: "Text is shaped with cosmic-text and drawn by glyphon. Everything below the QML API is Rust."
                color: "#6f7ea5"
                font.pixelSize: 13
            }
        }
    }
}
