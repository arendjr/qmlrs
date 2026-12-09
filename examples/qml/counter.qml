import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 520
    height: 600
    visible: true
    title: "qmlrs — Counter"
    color: "#0a1020"

    property int count: 0
    property color accent: count < 0 ? "#ff6b7a" : count > 5 ? "#3ddc97" : "#79a8ff"
    property string mood: count === 0 ? "Ready when you are" : count > 0 ? "Keep going!" : "Below zero"

    Rectangle {
        width: 420
        height: 420
        radius: 210
        color: "#101831"
        border.width: 1
        border.color: "#26335c"
        anchors.centerIn: parent

        Rectangle {
            width: 300
            height: 300
            radius: 150
            color: "#0c1428"
            border.width: 2
            border.color: window.accent
            anchors.centerIn: parent

            Text {
                text: window.count
                color: window.accent
                font.pixelSize: 104
                font.bold: true
                anchors.centerIn: parent
            }

            Text {
                text: window.mood
                color: "#8491b8"
                font.pixelSize: 15
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 42
            }
        }
    }

    Column {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        anchors.topMargin: 42
        spacing: 8

        Text {
            text: "QML on Rust"
            color: "#f4f7ff"
            font.pixelSize: 30
            font.bold: true
            anchors.horizontalCenter: parent.horizontalCenter
        }
        Text {
            text: "Boa JavaScript · wgpu rendering · zero Qt"
            color: "#7484ac"
            font.pixelSize: 13
            anchors.horizontalCenter: parent.horizontalCenter
        }
    }

    Row {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 44
        spacing: 12

        Rectangle {
            width: 132
            height: 48
            radius: 24
            color: minus.containsMouse ? "#24325d" : "#17203c"
            border.width: 1
            border.color: minus.containsMouse ? "#4865b0" : "#2a3558"

            Text {
                text: "−  Decrease"
                color: "#d8e1ff"
                font.pixelSize: 15
                anchors.centerIn: parent
            }
            MouseArea {
                id: minus
                anchors.fill: parent
                hoverEnabled: true
                onClicked: window.count -= 1
            }
        }

        Rectangle {
            width: 132
            height: 48
            radius: 24
            color: reset.containsMouse ? "#31406c" : window.accent
            border.width: 1
            border.color: "#9fc0ff"

            Text {
                text: "Reset"
                color: "#07101e"
                font.bold: true
                font.pixelSize: 15
                anchors.centerIn: parent
            }
            MouseArea {
                id: reset
                anchors.fill: parent
                hoverEnabled: true
                onClicked: window.count = 0
            }
        }

        Rectangle {
            width: 132
            height: 48
            radius: 24
            color: plus.containsMouse ? "#24325d" : "#17203c"
            border.width: 1
            border.color: plus.containsMouse ? "#4865b0" : "#2a3558"

            Text {
                text: "+  Increase"
                color: "#d8e1ff"
                font.pixelSize: 15
                anchors.centerIn: parent
            }
            MouseArea {
                id: plus
                anchors.fill: parent
                hoverEnabled: true
                onClicked: window.count += 1
            }
        }
    }
}
