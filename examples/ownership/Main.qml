import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 920
    height: 620
    visible: true
    title: "qmlrs — Property ownership"
    color: "#080d1a"

    property int baseWidth: 40
    property bool wide: false
    property int baseX: 20

    function toggleWide() {
        window.wide = !window.wide;
    }

    function increaseBaseWidth() {
        window.baseWidth += 10;
    }

    function startSlide() {
        slide.running = true;
    }

    function stopSlide() {
        slide.running = false;
    }

    function increaseBaseX() {
        window.baseX = Math.min(300, window.baseX + 10);
    }

    Text {
        x: 48
        y: 28
        text: "Property ownership"
        color: "#f4f7ff"
        font.pixelSize: 30
        font.bold: true
    }
    Text {
        x: 48
        y: 70
        text: "Live PropertyChanges bindings and animations that suspend and restore bindings"
        color: "#6879a3"
        font.pixelSize: 14
    }

    // ---------------------------------------------------------------------
    // State-owned bindings stay reactive
    // ---------------------------------------------------------------------
    Rectangle {
        x: 48
        y: 130
        width: 412
        height: 420
        radius: 24
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        Text {
            x: 24
            y: 18
            text: "Live PropertyChanges"
            color: "#d8e1ff"
            font.pixelSize: 17
            font.bold: true
        }

        Rectangle {
            x: 24
            y: 58
            width: 364
            height: 220
            radius: 18
            color: "#0c1428"
            border.width: 1
            border.color: "#223052"

            Rectangle {
                id: liveBox
                x: 20
                y: 36
                width: window.baseWidth
                height: 52
                radius: 12
                color: "#79a8ff"

                states: [
                    State {
                        name: "wide"
                        when: window.wide
                        PropertyChanges {
                            target: liveBox
                            width: window.baseWidth * 2
                            color: "#3ddc97"
                        }
                    }
                ]

                transitions: [
                    Transition {
                        from: "*"
                        to: "*"
                        NumberAnimation {
                            property: "width"
                            duration: 250
                            easing: Easing.OutCubic
                        }
                        ColorAnimation {
                            property: "color"
                            duration: 250
                        }
                    }
                ]

                Text {
                    anchors.centerIn: parent
                    text: window.wide ? "wide" : "live"
                    color: "#07101e"
                    font.pixelSize: 13
                    font.bold: true
                }
            }

            Text {
                x: 20
                y: 120
                width: 324
                height: 64
                text: "width: " + Math.round(liveBox.width) + "  ·  baseWidth: " + window.baseWidth + "  ·  state: " + (liveBox.state === "" ? "\"\"" : liveBox.state)
                color: "#8090b8"
                font.pixelSize: 13
                wrapMode: Text.WordWrap
            }
        }

        Row {
            x: 24
            y: 298
            spacing: 10

            Rectangle {
                width: 174
                height: 44
                radius: 22
                color: "#31406c"
                border.width: 1
                border.color: "#9fc0ff"

                Text {
                    anchors.centerIn: parent
                    text: window.wide ? "Leave state" : "Enter state"
                    color: "#f4f7ff"
                    font.pixelSize: 13
                    font.bold: true
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.toggleWide()
                }
            }

            Rectangle {
                width: 174
                height: 44
                radius: 22
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "baseWidth +10"
                    color: "#d8e1ff"
                    font.pixelSize: 13
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.increaseBaseWidth()
                }
            }
        }

        Text {
            x: 24
            y: 356
            width: 364
            height: 44
            text: "While the state is active, changing baseWidth re-evaluates the PropertyChanges expression and updates the box immediately."
            color: "#60719b"
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }

    // ---------------------------------------------------------------------
    // Animations suspend and restore existing bindings
    // ---------------------------------------------------------------------
    Rectangle {
        x: 500
        y: 130
        width: 412
        height: 420
        radius: 24
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        Text {
            x: 24
            y: 18
            text: "Animation binding restoration"
            color: "#d8e1ff"
            font.pixelSize: 17
            font.bold: true
        }

        Rectangle {
            x: 24
            y: 58
            width: 364
            height: 220
            radius: 18
            color: "#0c1428"
            border.width: 1
            border.color: "#223052"

            Rectangle {
                id: animationBox
                x: window.baseX
                y: 80
                width: 58
                height: 58
                radius: 29
                color: "#ffcf70"

                NumberAnimation {
                    id: slide
                    target: animationBox
                    property: "x"
                    to: 280
                    duration: 600
                    easing: Easing.Linear
                    running: false
                }
            }

            Text {
                x: 20
                y: 28
                width: 324
                text: "baseX: " + window.baseX + "  ·  x: " + Math.round(animationBox.x) + "  ·  running: " + (slide.running ? "true" : "false")
                color: "#8090b8"
                font.pixelSize: 13
            }
            Text {
                x: 20
                y: 158
                width: 324
                height: 40
                text: "The x property is bound to baseX. Starting the animation suspends that binding; stopping or completing restores it."
                color: "#60719b"
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
        }

        Row {
            x: 24
            y: 298
            spacing: 8

            Rectangle {
                width: 116
                height: 44
                radius: 22
                color: "#31406c"
                border.width: 1
                border.color: "#9fc0ff"

                Text {
                    anchors.centerIn: parent
                    text: "Animate"
                    color: "#f4f7ff"
                    font.pixelSize: 13
                    font.bold: true
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.startSlide()
                }
            }

            Rectangle {
                width: 116
                height: 44
                radius: 22
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Stop"
                    color: "#d8e1ff"
                    font.pixelSize: 13
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.stopSlide()
                }
            }

            Rectangle {
                width: 116
                height: 44
                radius: 22
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "baseX +10"
                    color: "#d8e1ff"
                    font.pixelSize: 13
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.increaseBaseX()
                }
            }
        }

        Text {
            x: 24
            y: 356
            width: 364
            height: 44
            text: "Changing baseX while the animation runs has no effect. Once the animation stops, the binding is restored and x tracks baseX again."
            color: "#60719b"
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }

    Text {
        x: 48
        y: 572
        width: 824
        height: 30
        text: "State-owned bindings and animation-owned properties both record the value source they superseded and restore it when their ownership ends."
        color: "#60719b"
        font.pixelSize: 13
        wrapMode: Text.WordWrap
    }
}
