import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 960
    height: 640
    visible: true
    title: "qmlrs — Transforms"
    color: "#080d1a"

    FpsCounter {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 22
    }

    Text {
        x: 48
        y: 34
        text: "Transforms"
        color: "#f4f7ff"
        font.pixelSize: 30
        font.bold: true
    }
    Text {
        x: 48
        y: 74
        text: "Rotation, scale and translation, including inherited container transforms"
        color: "#6879a3"
        font.pixelSize: 14
    }

    Rectangle {
        id: rotating
        x: 100
        y: 160
        width: 170
        height: 170
        radius: 24
        color: "#16213d"
        border.width: 2
        border.color: "#79a8ff"

        Rectangle {
            x: 28
            y: 28
            width: 114
            height: 114
            radius: 18
            color: "#79a8ff"
        }

        NumberAnimation {
            target: rotating
            property: "rotation"
            from: -18
            to: 18
            duration: 1800
            loops: Animation.Infinite
            easing: Easing.InOutBack
            running: true
        }
    }
    Text {
        x: 100
        y: 345
        text: "rotation: direct property"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Rectangle {
        id: transformCard
        x: 390
        y: 160
        width: 170
        height: 170
        radius: 24
        color: "#152c2b"
        border.width: 2
        border.color: "#3ddc97"

        transform: [
            Rotation {
                id: tilt
                angle: 0
                origin.x: 85
                origin.y: 85
            },
            Scale {
                id: pulse
                xScale: 1
                yScale: 1
                origin.x: 85
                origin.y: 85
            }
        ]

        Rectangle {
            x: 38
            y: 38
            width: 94
            height: 94
            radius: 20
            color: "#3ddc97"
        }

        SequentialAnimation {
            running: true
            loops: Animation.Infinite
            NumberAnimation {
                target: tilt
                property: "angle"
                from: -22
                to: 22
                duration: 900
                easing: Easing.InOutQuad
            }
            NumberAnimation {
                target: tilt
                property: "angle"
                from: 22
                to: -22
                duration: 900
                easing: Easing.InOutQuad
            }
        }
        SequentialAnimation {
            running: true
            loops: Animation.Infinite
            NumberAnimation {
                target: pulse
                property: "xScale"
                from: 1.0
                to: 1.22
                duration: 700
            }
            NumberAnimation {
                target: pulse
                property: "yScale"
                from: 1.22
                to: 1.0
                duration: 700
            }
        }
    }
    Text {
        x: 390
        y: 345
        text: "transform: [ Rotation, Scale ]"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Rectangle {
        id: parentTransform
        x: 680
        y: 160
        width: 170
        height: 170
        radius: 24
        color: "#241b34"
        border.width: 2
        border.color: "#d58cff"

        Rectangle {
            x: 70
            y: 22
            width: 32
            height: 126
            radius: 16
            color: "#d58cff"
        }
        Rectangle {
            x: 22
            y: 70
            width: 126
            height: 32
            radius: 16
            color: "#b071dd"
        }

        NumberAnimation {
            target: parentTransform
            property: "rotation"
            from: 0
            to: 360
            duration: 6000
            loops: Animation.Infinite
            easing: Easing.Linear
            running: true
        }
    }
    Text {
        x: 680
        y: 345
        text: "inherited by child items"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Rectangle {
        x: 100
        y: 430
        width: 750
        height: 120
        radius: 20
        color: "#10192f"
        border.width: 1
        border.color: "#233252"

        Rectangle {
            id: translated
            x: 60
            y: 35
            width: 50
            height: 50
            radius: 25
            color: "#ffcf70"
            transform: Translate {
                id: shuttle
                x: 0
                y: 0
            }
        }

        SequentialAnimation {
            running: true
            loops: Animation.Infinite
            NumberAnimation {
                target: shuttle
                property: "x"
                from: 0
                to: 560
                duration: 1700
                easing: Easing.InOutSine
            }
            NumberAnimation {
                target: shuttle
                property: "x"
                from: 560
                to: 0
                duration: 1700
                easing: Easing.InOutSine
            }
        }
    }
    Text {
        x: 100
        y: 555
        text: "Translate { }"
        color: "#8090b8"
        font.pixelSize: 13
    }
}
