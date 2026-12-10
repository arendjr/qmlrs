import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 960
    height: 640
    visible: true
    title: "qmlrs — Animations"
    color: "#080d1a"

    FpsCounter {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 22
    }

    Text {
        x: 48
        y: 34
        text: "Animation playground"
        color: "#f4f7ff"
        font.pixelSize: 30
        font.bold: true
    }
    Text {
        x: 48
        y: 74
        text: "Number, color, sequential and parallel animations at 120 Hz"
        color: "#6879a3"
        font.pixelSize: 14
    }

    Rectangle {
        id: traveler
        x: 80
        y: 150
        width: 92
        height: 92
        radius: 20
        color: "#ff6b7a"

        NumberAnimation {
            target: traveler
            property: "x"
            from: 80
            to: 780
            duration: 2400
            loops: Animation.Infinite
            easing: Easing.InOutQuad
            running: true
        }
        SequentialAnimation {
            running: true
            loops: Animation.Infinite
            ColorAnimation {
                target: traveler
                property: "color"
                from: "#ff6b7a"
                to: "#3ddc97"
                duration: 1000
            }
            ColorAnimation {
                target: traveler
                property: "color"
                from: "#3ddc97"
                to: "#79a8ff"
                duration: 1000
            }
            ColorAnimation {
                target: traveler
                property: "color"
                from: "#79a8ff"
                to: "#ff6b7a"
                duration: 1000
            }
        }
    }

    Text {
        text: "NumberAnimation + ColorAnimation"
        color: "#8090b8"
        font.pixelSize: 13
        x: 80
        y: 252
    }

    Rectangle {
        id: sequencer
        x: 100
        y: 360
        width: 78
        height: 78
        radius: 14
        color: "#7ee2b8"
        border.width: 1
        border.color: "#b8ffe1"

        SequentialAnimation {
            running: true
            loops: Animation.Infinite
            NumberAnimation {
                target: sequencer
                property: "x"
                from: 100
                to: 720
                duration: 1400
                easing: Easing.InOutCubic
            }
            NumberAnimation {
                target: sequencer
                property: "y"
                from: 360
                to: 470
                duration: 700
                easing: Easing.OutCubic
            }
            NumberAnimation {
                target: sequencer
                property: "x"
                from: 720
                to: 100
                duration: 1400
                easing: Easing.InOutCubic
            }
            NumberAnimation {
                target: sequencer
                property: "y"
                from: 470
                to: 360
                duration: 700
                easing: Easing.InCubic
            }
        }
    }

    Text {
        text: "SequentialAnimation"
        color: "#8090b8"
        font.pixelSize: 13
        x: 100
        y: 322
    }

    Rectangle {
        id: spinner
        x: 480
        y: 390
        width: 96
        height: 96
        radius: 24
        color: "#1b294a"
        border.width: 2
        border.color: "#79a8ff"

        ParallelAnimation {
            running: true
            loops: Animation.Infinite
            NumberAnimation {
                target: spinner
                property: "rotation"
                from: 0
                to: 360
                duration: 3200
                easing: Easing.Linear
            }
            SequentialAnimation {
                NumberAnimation {
                    target: spinner
                    property: "scale"
                    from: 1.0
                    to: 1.35
                    duration: 650
                    easing: Easing.OutBack
                }
                NumberAnimation {
                    target: spinner
                    property: "scale"
                    from: 1.35
                    to: 1.0
                    duration: 650
                    easing: Easing.InBack
                }
            }
        }
    }

    Text {
        text: "Parallel rotation + scale"
        color: "#8090b8"
        font.pixelSize: 13
        x: 470
        y: 500
    }

    Rectangle {
        x: 80
        y: 565
        width: 760
        height: 8
        radius: 4
        color: "#141e35"

        Rectangle {
            height: 8
            radius: 4
            color: "#d58cff"
            NumberAnimation {
                target: parent
                property: "width"
                from: 20
                to: 760
                duration: 2600
                loops: Animation.Infinite
                easing: Easing.InOutQuart
                running: true
            }
        }
    }
    Text {
        x: 80
        y: 582
        text: "Animated width · property bindings stay reactive"
        color: "#6879a3"
        font.pixelSize: 12
    }
}
