import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 960
    height: 1120
    visible: true
    title: "qmlrs — States, Transitions & Behavior"
    color: "#080d1a"

    property bool whenEnabled: false
    property int scriptRuns: 0
    property string scriptLog: "No scripts run yet"

    function toggleWhen() {
        window.whenEnabled = !window.whenEnabled;
    }

    function setExtendState(name) {
        extendStage.state = name;
    }

    function runScript(name) {
        scriptCard.state = name;
    }

    function resetScripts() {
        scriptCard.state = "";
        window.scriptRuns = 0;
        window.scriptLog = "No scripts run yet";
    }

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
        x: 68
        y: 558
        text: "State.when · State.extend · StateChangeScript"
        color: "#d8e1ff"
        font.pixelSize: 20
        font.bold: true
    }

    // ---------------------------------------------------------------------
    // State.when
    // ---------------------------------------------------------------------
    Rectangle {
        x: 68
        y: 600
        width: 260
        height: 420
        radius: 22
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        Text {
            x: 22
            y: 18
            text: "State.when"
            color: "#d8e1ff"
            font.pixelSize: 17
            font.bold: true
        }

        Rectangle {
            id: whenStage
            x: 22
            y: 56
            width: 216
            height: 220
            radius: 16
            color: "#0c1428"
            border.width: 1
            border.color: "#223052"

            states: [
                State {
                    name: "whenActive"
                    when: window.whenEnabled
                    PropertyChanges {
                        target: whenPill
                        y: 150
                        width: 180
                        color: "#3ddc97"
                    }
                }
            ]

            transitions: [
                Transition {
                    from: "*"
                    to: "*"
                    NumberAnimation {
                        property: "y"
                        duration: 280
                        easing: Easing.OutCubic
                    }
                    NumberAnimation {
                        property: "width"
                        duration: 280
                        easing: Easing.OutCubic
                    }
                    ColorAnimation {
                        property: "color"
                        duration: 280
                    }
                }
            ]

            Rectangle {
                id: whenPill
                x: 18
                y: 18
                width: 80
                height: 44
                radius: 12
                color: "#79a8ff"

                Text {
                    anchors.centerIn: parent
                    text: whenStage.state === "" ? "default" : "when"
                    color: "#07101e"
                    font.pixelSize: 14
                    font.bold: true
                }
            }
        }

        Text {
            x: 22
            y: 292
            width: 216
            text: "state: " + (whenStage.state === "" ? "\"\"" : whenStage.state)
            color: "#8090b8"
            font.pixelSize: 13
        }

        Rectangle {
            x: 22
            y: 318
            width: 216
            height: 44
            radius: 22
            color: "#31406c"
            border.width: 1
            border.color: "#9fc0ff"

            Text {
                anchors.centerIn: parent
                text: window.whenEnabled ? "Disable condition" : "Enable condition"
                color: "#f4f7ff"
                font.pixelSize: 14
                font.bold: true
            }
            MouseArea {
                anchors.fill: parent
                onClicked: window.toggleWhen()
            }
        }

        Text {
            x: 22
            y: 370
            width: 216
            height: 44
            text: "The first state whose when condition is true wins; false returns to the default state."
            color: "#60719b"
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }

    // ---------------------------------------------------------------------
    // State.extend
    // ---------------------------------------------------------------------
    Rectangle {
        x: 350
        y: 600
        width: 260
        height: 420
        radius: 22
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        Text {
            x: 22
            y: 18
            text: "State.extend"
            color: "#d8e1ff"
            font.pixelSize: 17
            font.bold: true
        }

        Rectangle {
            id: extendStage
            x: 22
            y: 56
            width: 216
            height: 220
            radius: 16
            color: "#0c1428"
            border.width: 1
            border.color: "#223052"

            states: [
                State {
                    name: "base"
                    PropertyChanges {
                        target: extendBox
                        width: 160
                        color: "#ffcf70"
                    }
                },
                State {
                    name: "derived"
                    extend: "base"
                    PropertyChanges {
                        target: extendBox
                        height: 120
                        color: "#d58cff"
                    }
                }
            ]

            transitions: [
                Transition {
                    from: "*"
                    to: "*"
                    NumberAnimation {
                        property: "width"
                        duration: 280
                        easing: Easing.OutCubic
                    }
                    NumberAnimation {
                        property: "height"
                        duration: 280
                        easing: Easing.OutCubic
                    }
                    ColorAnimation {
                        property: "color"
                        duration: 280
                    }
                }
            ]

            Rectangle {
                id: extendBox
                x: 18
                y: 18
                width: 80
                height: 44
                radius: 12
                color: "#79a8ff"

                Text {
                    anchors.centerIn: parent
                    text: extendStage.state === "" ? "default" : extendStage.state
                    color: "#07101e"
                    font.pixelSize: 13
                    font.bold: true
                }
            }
        }

        Text {
            x: 22
            y: 292
            width: 216
            text: "state: " + (extendStage.state === "" ? "\"\"" : extendStage.state)
            color: "#8090b8"
            font.pixelSize: 13
        }

        Row {
            x: 22
            y: 318
            spacing: 10

            Rectangle {
                width: 103
                height: 44
                radius: 22
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Base"
                    color: "#d8e1ff"
                    font.pixelSize: 14
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.setExtendState("base")
                }
            }

            Rectangle {
                width: 103
                height: 44
                radius: 22
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Derived"
                    color: "#d8e1ff"
                    font.pixelSize: 14
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.setExtendState("derived")
                }
            }
        }

        Text {
            x: 22
            y: 370
            width: 216
            height: 44
            text: "The derived state inherits the base width; its height and color override the base changes."
            color: "#60719b"
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }

    // ---------------------------------------------------------------------
    // StateChangeScript
    // ---------------------------------------------------------------------
    Rectangle {
        id: scriptCard
        x: 632
        y: 600
        width: 260
        height: 420
        radius: 22
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        states: [
            State {
                name: "baseScript"
                StateChangeScript {
                    name: "baseScriptAction"
                    script: {
                        window.scriptRuns += 1;
                        window.scriptLog = "Base state entered";
                    }
                }
            },
            State {
                name: "extendedScript"
                extend: "baseScript"
                StateChangeScript {
                    name: "extendedScriptAction"
                    source: "window.scriptRuns += 10; window.scriptLog = 'Extended script chain'"
                }
            }
        ]

        Text {
            x: 22
            y: 18
            text: "StateChangeScript"
            color: "#d8e1ff"
            font.pixelSize: 17
            font.bold: true
        }

        Rectangle {
            x: 22
            y: 56
            width: 216
            height: 220
            radius: 16
            color: "#0c1428"
            border.width: 1
            border.color: "#223052"

            Text {
                x: 18
                y: 18
                text: "runs: " + window.scriptRuns
                color: "#f4f7ff"
                font.pixelSize: 18
                font.bold: true
            }
            Text {
                x: 18
                y: 54
                width: 180
                height: 40
                text: window.scriptLog
                color: "#8090b8"
                font.pixelSize: 13
                wrapMode: Text.WordWrap
            }
            Rectangle {
                x: 18
                y: 112
                height: 8
                radius: 4
                width: 24 + Math.min(168, window.scriptRuns * 12)
                color: scriptCard.state === "" ? "#31406c" : "#3ddc97"
            }
            Text {
                x: 18
                y: 138
                width: 180
                height: 60
                text: scriptCard.state === "" ? "Select a state to run its scripts." : "Active state: " + scriptCard.state
                color: "#60719b"
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
        }

        Row {
            x: 22
            y: 318
            spacing: 9

            Rectangle {
                width: 66
                height: 44
                radius: 22
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Base"
                    color: "#d8e1ff"
                    font.pixelSize: 12
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.runScript("baseScript")
                }
            }

            Rectangle {
                width: 66
                height: 44
                radius: 22
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Chain"
                    color: "#d8e1ff"
                    font.pixelSize: 12
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.runScript("extendedScript")
                }
            }

            Rectangle {
                width: 66
                height: 44
                radius: 22
                color: "#17203c"
                border.width: 1
                border.color: "#2a3558"

                Text {
                    anchors.centerIn: parent
                    text: "Reset"
                    color: "#d8e1ff"
                    font.pixelSize: 12
                }
                MouseArea {
                    anchors.fill: parent
                    onClicked: window.resetScripts()
                }
            }
        }

        Text {
            x: 22
            y: 370
            width: 216
            height: 44
            text: "Scripts run when the state is entered. Extended states run their base scripts first."
            color: "#60719b"
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }

    Text {
        x: 48
        y: 1048
        width: 864
        height: 40
        text: "States drive PropertyChanges and also support State.when, State.extend and StateChangeScript. Transitions animate every changed property, while Behavior intercepts direct and bound property writes."
        color: "#60719b"
        font.pixelSize: 13
        wrapMode: Text.WordWrap
    }
}
