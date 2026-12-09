import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 960
    height: 640
    visible: true
    title: "qmlrs — States, Transitions & Behavior"
    color: "#080d1a"

    FpsCounter {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 22
    }

    Text {
        x: 48
        y: 34
        text: "States, transitions & Behavior"
        color: "#f4f7ff"
        font.pixelSize: 30
        font.bold: true
    }
    Text {
        x: 48
        y: 74
        text: "PropertyChanges, animated transitions and per-property Behavior animations"
        color: "#6879a3"
        font.pixelSize: 14
    }

    Rectangle {
        x: 48
        y: 130
        width: 430
        height: 400
        radius: 24
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        Text {
            x: 24
            y: 18
            text: "State machine"
            color: "#d8e1ff"
            font.pixelSize: 17
            font.bold: true
        }

        Rectangle {
            id: stage
            x: 24
            y: 58
            width: 382
            height: 262
            radius: 18
            color: "#0c1428"
            border.width: 1
            border.color: "#223052"
            state: "resting"

            states: [
                State {
                    name: "resting"
                    PropertyChanges {
                        target: pill
                        x: 26
                        y: 176
                        width: 110
                        height: 52
                        radius: 26
                        color: "#79a8ff"
                    }
                },
                State {
                    name: "wide"
                    PropertyChanges {
                        target: pill
                        x: 26
                        y: 26
                        width: 330
                        height: 62
                        radius: 18
                        color: "#3ddc97"
                    }
                },
                State {
                    name: "tall"
                    PropertyChanges {
                        target: pill
                        x: 130
                        y: 26
                        width: 84
                        height: 202
                        radius: 42
                        color: "#d58cff"
                    }
                }
            ]

            transitions: [
                Transition {
                    from: "*"
                    to: "*"
                    ParallelAnimation {
                        NumberAnimation {
                            property: "x"
                            duration: 360
                            easing: Easing.OutCubic
                        }
                        NumberAnimation {
                            property: "y"
                            duration: 360
                            easing: Easing.OutCubic
                        }
                        NumberAnimation {
                            property: "width"
                            duration: 360
                            easing: Easing.OutCubic
                        }
                        NumberAnimation {
                            property: "height"
                            duration: 360
                            easing: Easing.OutCubic
                        }
                        NumberAnimation {
                            property: "radius"
                            duration: 360
                            easing: Easing.OutCubic
                        }
                        ColorAnimation {
                            property: "color"
                            duration: 360
                        }
                    }
                }
            ]

            Rectangle {
                id: pill
                x: 26
                y: 176
                width: 110
                height: 52
                radius: 26
                color: "#79a8ff"

                Text {
                    anchors.centerIn: parent
                    text: "pill"
                    color: "#07101e"
                    font.pixelSize: 15
                    font.bold: true
                }
            }
        }

        Row {
            x: 24
            y: 334
            spacing: 11

            Rectangle {
                width: 115
                height: 42
                radius: 21
                color: stage.state === "resting" ? "#31406c" : "#17203c"
                border.width: 1
                border.color: stage.state === "resting" ? "#9fc0ff" : "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Resting"
                    color: "#d8e1ff"
                    font.pixelSize: 14
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: stage.state = "resting"
                }
            }

            Rectangle {
                width: 115
                height: 42
                radius: 21
                color: stage.state === "wide" ? "#31406c" : "#17203c"
                border.width: 1
                border.color: stage.state === "wide" ? "#9fc0ff" : "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Wide"
                    color: "#d8e1ff"
                    font.pixelSize: 14
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: stage.state = "wide"
                }
            }

            Rectangle {
                width: 115
                height: 42
                radius: 21
                color: stage.state === "tall" ? "#31406c" : "#17203c"
                border.width: 1
                border.color: stage.state === "tall" ? "#9fc0ff" : "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Tall"
                    color: "#d8e1ff"
                    font.pixelSize: 14
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: stage.state = "tall"
                }
            }
        }
    }

    Rectangle {
        id: behaviorCard
        x: 500
        y: 130
        width: 412
        height: 400
        radius: 24
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        property int hue: 0

        Text {
            x: 24
            y: 18
            text: "Behavior"
            color: "#d8e1ff"
            font.pixelSize: 17
            font.bold: true
        }

        Rectangle {
            id: behaviorTrack
            x: 24
            y: 58
            width: 364
            height: 262
            radius: 18
            color: "#0c1428"
            border.width: 1
            border.color: "#223052"

            Rectangle {
                id: dot
                x: 24
                y: 36
                width: 64
                height: 64
                radius: 32
                color: behaviorCard.hue === 0 ? "#ffcf70" : behaviorCard.hue === 1 ? "#3ddc97" : "#d58cff"

                Behavior on x {
                    NumberAnimation {
                        duration: 420
                        easing: Easing.OutBack
                    }
                }
                Behavior on y {
                    NumberAnimation {
                        duration: 420
                        easing: Easing.OutBack
                    }
                }
                Behavior on color {
                    ColorAnimation {
                        duration: 280
                    }
                }

                MouseArea {
                    anchors.fill: parent
                    onClicked: behaviorCard.hue = (behaviorCard.hue + 1) % 3
                }
            }
        }

        Row {
            x: 24
            y: 334
            spacing: 9

            Rectangle {
                width: 82
                height: 42
                radius: 21
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Left"
                    color: "#d8e1ff"
                    font.pixelSize: 13
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: {
                        dot.x = 24;
                        dot.y = 36;
                    }
                }
            }

            Rectangle {
                width: 82
                height: 42
                radius: 21
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Middle"
                    color: "#d8e1ff"
                    font.pixelSize: 13
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: {
                        dot.x = 150;
                        dot.y = 100;
                    }
                }
            }

            Rectangle {
                width: 82
                height: 42
                radius: 21
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Right"
                    color: "#d8e1ff"
                    font.pixelSize: 13
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: {
                        dot.x = 276;
                        dot.y = 36;
                    }
                }
            }

            Rectangle {
                width: 82
                height: 42
                radius: 21
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Hue"
                    color: "#d8e1ff"
                    font.pixelSize: 13
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: behaviorCard.hue = (behaviorCard.hue + 1) % 3
                }
            }
        }
    }

    Text {
        x: 48
        y: 556
        width: 864
        height: 52
        text: "States drive PropertyChanges; Transition animations interpolate every changed property. Behavior intercepts direct and bound property writes, animating from the current value. Click the pill to change its color."
        color: "#60719b"
        font.pixelSize: 13
        wrapMode: Text.WordWrap
    }
}
