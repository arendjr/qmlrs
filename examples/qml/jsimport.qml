import QtQuick 2.15
import QtQuick.Window 2.15
import "js/toolbox.js" as Toolbox

Window {
    id: window
    width: 960
    height: 640
    visible: true
    title: "qmlrs — JavaScript Imports"
    color: "#080d1a"

    property int clicks: 0
    property int moduleVisits: 0
    property color accent: Toolbox.accent(clicks)

    FpsCounter {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 22
    }

    Text {
        x: 48
        y: 34
        text: "JavaScript module imports"
        color: window.accent
        font.pixelSize: 30
        font.bold: true
    }
    Text {
        x: 48
        y: 74
        text: "import \"js/toolbox.js\" as Toolbox"
        color: "#6879a3"
        font.pixelSize: 14
    }

    Rectangle {
        x: 48
        y: 130
        width: 430
        height: 390
        radius: 24
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        Text {
            x: 24
            y: 18
            text: "Functions from the module"
            color: "#d8e1ff"
            font.pixelSize: 17
            font.bold: true
        }

        Rectangle {
            id: swatch
            x: 24
            y: 58
            width: 382
            height: 178
            radius: 20
            color: window.accent
            border.width: 1
            border.color: "#334363"

            Behavior on color {
                ColorAnimation {
                    duration: 240
                }
            }

            Text {
                anchors.centerIn: parent
                text: Toolbox.describe(window.clicks)
                color: "#07101e"
                font.pixelSize: 26
                font.bold: true
            }
        }

        Text {
            x: 24
            y: 252
            text: "Toolbox.accent(clicks) = " + Toolbox.accent(window.clicks)
            color: "#8090b8"
            font.pixelSize: 14
        }
        Text {
            x: 24
            y: 276
            text: "Toolbox.describe(clicks) = \"" + Toolbox.describe(window.clicks) + "\""
            color: "#60719b"
            font.pixelSize: 13
        }

        Rectangle {
            x: 24
            y: 316
            width: 160
            height: 46
            radius: 23
            color: "#31406c"
            border.width: 1
            border.color: "#9fc0ff"

            Text {
                anchors.centerIn: parent
                text: "Interact"
                color: "#f4f7ff"
                font.pixelSize: 15
                font.bold: true
            }
            MouseArea {
                anchors.fill: parent
                onClicked: window.clicks += 1
            }
        }

        Rectangle {
            x: 196
            y: 316
            width: 120
            height: 46
            radius: 23
            color: "#17203c"
            border.width: 1
            border.color: "#2a3558"

            Text {
                anchors.centerIn: parent
                text: "Reset"
                color: "#d8e1ff"
                font.pixelSize: 15
            }
            MouseArea {
                anchors.fill: parent
                onClicked: window.clicks = 0
            }
        }
    }

    Rectangle {
        x: 500
        y: 130
        width: 412
        height: 390
        radius: 24
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        Text {
            x: 24
            y: 18
            text: "Private module state"
            color: "#d8e1ff"
            font.pixelSize: 17
            font.bold: true
        }

        Text {
            x: 24
            y: 62
            text: "visitCount stays inside toolbox.js"
            color: "#6879a3"
            font.pixelSize: 13
        }
        Text {
            x: 24
            y: 92
            text: "Toolbox.nextVisit() calls: " + window.moduleVisits
            color: "#d8e1ff"
            font.pixelSize: 15
        }

        Rectangle {
            x: 24
            y: 136
            width: 364
            height: 16
            radius: 8
            color: "#17203c"

            Rectangle {
                x: 0
                y: 0
                height: 16
                radius: 8
                width: 36 + Toolbox.phase(window.moduleVisits) * 328
                color: Toolbox.accent(window.moduleVisits)
            }
        }

        Text {
            x: 24
            y: 166
            text: "Toolbox.phase(" + window.moduleVisits + ") = " + Toolbox.phase(window.moduleVisits).toFixed(2)
            color: "#8090b8"
            font.pixelSize: 13
        }

        Rectangle {
            x: 24
            y: 208
            width: 240
            height: 46
            radius: 23
            color: "#241b34"
            border.width: 1
            border.color: "#d58cff"

            Text {
                anchors.centerIn: parent
                text: "Call Toolbox.nextVisit()"
                color: "#f4f7ff"
                font.pixelSize: 14
                font.bold: true
            }
            MouseArea {
                anchors.fill: parent
                onClicked: window.moduleVisits = Toolbox.nextVisit()
            }
        }

        Text {
            x: 24
            y: 282
            width: 364
            height: 76
            text: "The module is evaluated once per engine. Top-level functions and variables are exposed through live getters, so Toolbox.visits() sees updates made by Toolbox.nextVisit()."
            color: "#60719b"
            font.pixelSize: 13
            wrapMode: Text.WordWrap
        }
    }

    Text {
        x: 48
        y: 548
        width: 864
        height: 56
        text: "JavaScript imports are isolated per component and support both aliased namespaces (import \"file.js\" as Alias) and unqualified imports. Modules can use Math, JSON and the other ECMAScript built-ins."
        color: "#60719b"
        font.pixelSize: 13
        wrapMode: Text.WordWrap
    }
}
