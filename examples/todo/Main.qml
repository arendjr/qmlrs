import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 720
    height: 760
    visible: true
    title: "qmlrs — Rust model todo"
    color: "#0a1020"

    function addTodo() {
        const title = input.text.trim();
        if (title.length > 0) {
            backend.add(title);
            input.text = "";
        }
    }

    Column {
        anchors.fill: parent
        anchors.margins: 32
        spacing: 20

        Column {
            width: parent.width
            spacing: 6
            Text {
                text: "Today"
                color: "#f4f7ff"
                font.pixelSize: 34
                font.bold: true
            }
            Text {
                text: "A QML view driven by a Rust ListModel"
                color: "#7786ad"
                font.pixelSize: 14
            }
        }

        Rectangle {
            width: parent.width
            height: 54
            radius: 12
            color: "#131c34"
            border.width: 1
            border.color: input.activeFocus ? "#5d84df" : "#263354"

            TextInput {
                id: input
                x: 16
                width: parent.width - 124
                height: parent.height
                color: "#eef3ff"
                font.pixelSize: 16
                verticalAlignment: Text.AlignVCenter
                placeholderText: "What needs doing?"
                onAccepted: window.addTodo()
            }

            Rectangle {
                width: 88
                height: 38
                radius: 8
                anchors.right: parent.right
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                color: addArea.containsMouse ? "#7ba6ff" : "#5d84df"

                Text {
                    text: "Add"
                    color: "#07101e"
                    font.bold: true
                    font.pixelSize: 14
                    anchors.centerIn: parent
                }
                MouseArea {
                    id: addArea
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: window.addTodo()
                }
            }
        }

        ListView {
            id: list
            width: parent.width
            height: parent.height - 260
            model: backend.todos
            spacing: 9
            clip: true

            delegate: Rectangle {
                width: list.width
                height: 56
                radius: 11
                color: done ? "#102820" : "#131c34"
                border.width: 1
                border.color: done ? "#2d6b4d" : "#263354"

                Text {
                    anchors.left: parent.left
                    anchors.leftMargin: 18
                    anchors.verticalCenter: parent.verticalCenter
                    text: (done ? "✓   " : "○   ") + title
                    color: done ? "#7ee2b8" : "#e8eeff"
                    font.pixelSize: 16
                    font.bold: done
                }

                Text {
                    anchors.right: parent.right
                    anchors.rightMargin: 18
                    anchors.verticalCenter: parent.verticalCenter
                    text: done ? "done" : "tap to toggle"
                    color: done ? "#3e8c68" : "#61719a"
                    font.pixelSize: 12
                }

                MouseArea {
                    anchors.fill: parent
                    onClicked: backend.toggle(index)
                }
            }
        }

        Text {
            width: parent.width
            text: "Rust model · " + backend.todos.count + " items"
            color: "#61719a"
            font.pixelSize: 12
        }
    }
}
