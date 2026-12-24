import QtQuick 2.15
import QtQuick.Window 2.15
import QtQuick.Controls 2.15

Window {
    id: window
    width: 1120
    height: 1120
    visible: true
    title: "qmlrs — Controls gallery"
    icon: "assets/qmlrs-logo.png"
    color: system.window

    property int clicks: 0
    property bool emphasize: false
    property string name: ""
    property int selectedCell: -1
    property int sizeChoice: 1
    property bool notifications: true

    SystemPalette {
        id: system
        colorGroup: SystemPalette.Active
    }

    Column {
        anchors.fill: parent
        anchors.margins: 32
        spacing: 18

        Row {
            id: header
            width: parent.width
            height: 92
            spacing: 18

            Image {
                width: 92
                height: 92
                source: "assets/qmlrs-logo.png"
                fillMode: Image.PreserveAspectFit
                smooth: true
            }

            Column {
                width: header.width - 110
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6

                Label {
                    text: "QtQuick controls gallery"
                    font.pixelSize: 30
                    font.bold: true
                    color: system.windowText
                }
                Label {
                    width: parent.width
                    text: "Low-level QtQuick primitives and the embedded QtQuick.Controls, both driven by the active system palette and UI font."
                    color: system.placeholderText
                    font.pixelSize: 14
                    wrapMode: Text.WordWrap
                }
            }
        }

        Row {
            id: topRow
            width: parent.width
            height: 350
            spacing: 18

            // -----------------------------------------------------------------
            // High-level QtQuick.Controls
            // -----------------------------------------------------------------
            Rectangle {
                width: (topRow.width - 18) / 2
                height: topRow.height
                radius: 16
                color: system.base
                border.width: 1
                border.color: window.emphasize ? system.accent : system.mid

                Column {
                    id: controlsColumn
                    anchors.fill: parent
                    anchors.margins: 22
                    spacing: 10

                    Label {
                        text: "High-level controls"
                        font.pixelSize: 20
                        font.bold: true
                    }
                    Label {
                        width: controlsColumn.width
                        text: "Embedded QtQuick.Controls read Control.palette and Control.font, so they follow the same theme as SystemPalette."
                        color: system.placeholderText
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }

                    Row {
                        spacing: 10

                        Button {
                            id: clickButton
                            text: window.clicks === 0 ? "Click me" : "Clicked " + window.clicks + "×"
                            onClicked: window.clicks += 1
                        }
                        Button {
                            text: "Emphasize"
                            checkable: true
                            checked: window.emphasize
                            onToggled: window.emphasize = checked
                        }
                        Button {
                            text: "Disabled"
                            enabled: false
                        }
                    }

                    Row {
                        spacing: 10

                        CheckBox {
                            id: accentCheck
                            text: "Accent border"
                            checked: window.emphasize
                            onToggled: window.emphasize = checked
                        }
                        Label {
                            text: window.clicks === 0 ? "No clicks yet" : window.clicks + " click" + (window.clicks === 1 ? "" : "s")
                            height: accentCheck.implicitHeight
                            color: system.placeholderText
                            verticalAlignment: Text.AlignVCenter
                        }
                        ToolButton {
                            text: "Reset clicks"
                            onClicked: window.clicks = 0
                        }
                    }

                    Row {
                        spacing: 12

                        TextField {
                            id: nameField
                            width: 210
                            placeholderText: "Type a name"
                            onTextChanged: window.name = text
                        }
                        Label {
                            width: controlsColumn.width - 222
                            height: nameField.implicitHeight
                            text: window.name.length > 0 ? "Hello, " + window.name + "!" : "Live binding from TextField"
                            color: system.placeholderText
                            verticalAlignment: Text.AlignVCenter
                            elide: Text.ElideRight
                        }
                        ToolButton {
                            text: "Clear field"
                            onClicked: nameField.text = ""
                        }
                    }
                }
            }

            // -----------------------------------------------------------------
            // Low-level QtQuick primitives
            // -----------------------------------------------------------------
            Rectangle {
                width: (topRow.width - 18) / 2
                height: topRow.height
                radius: 16
                color: system.base
                border.width: 1
                border.color: system.mid

                Column {
                    id: primitivesColumn
                    anchors.fill: parent
                    anchors.margins: 22
                    spacing: 10

                    Label {
                        text: "Low-level primitives"
                        font.pixelSize: 20
                        font.bold: true
                    }
                    Label {
                        width: primitivesColumn.width
                        text: "Rectangle, gradients, borders, transforms, hover and a raw TextInput are composed directly from QtQuick items."
                        color: system.placeholderText
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }

                    Row {
                        spacing: 12

                        Rectangle {
                            width: 74
                            height: 74
                            radius: 14
                            border.width: 1
                            border.color: system.mid
                            gradient: Gradient {
                                GradientStop {
                                    position: 0.0
                                    color: system.highlight
                                }
                                GradientStop {
                                    position: 1.0
                                    color: system.accent
                                }
                            }
                        }

                        Rectangle {
                            id: hoverTile
                            width: 132
                            height: 74
                            radius: 12
                            color: hoverArea.containsMouse ? system.midlight : system.alternateBase
                            border.width: 1
                            border.color: hoverArea.containsMouse ? system.accent : system.mid

                            Label {
                                anchors.centerIn: parent
                                text: "Hover me"
                                font.pixelSize: 13
                            }

                            MouseArea {
                                id: hoverArea
                                anchors.fill: parent
                                hoverEnabled: true
                            }
                        }

                        Item {
                            width: 74
                            height: 74

                            Rectangle {
                                width: 46
                                height: 46
                                anchors.centerIn: parent
                                radius: 10
                                color: system.highlight
                                border.width: 1
                                border.color: system.accent
                                transform: Rotation {
                                    origin.x: 23
                                    origin.y: 23
                                    axis.x: 0
                                    axis.y: 0
                                    axis.z: 1
                                    angle: 18
                                }
                            }
                        }
                    }

                    Label {
                        text: "SystemPalette roles"
                        color: system.placeholderText
                        font.pixelSize: 11
                    }

                    Row {
                        spacing: 8

                        Rectangle {
                            width: 46
                            height: 24
                            radius: 5
                            color: system.window
                            border.width: 1
                            border.color: system.mid
                        }
                        Rectangle {
                            width: 46
                            height: 24
                            radius: 5
                            color: system.base
                            border.width: 1
                            border.color: system.mid
                        }
                        Rectangle {
                            width: 46
                            height: 24
                            radius: 5
                            color: system.button
                            border.width: 1
                            border.color: system.mid
                        }
                        Rectangle {
                            width: 46
                            height: 24
                            radius: 5
                            color: system.highlight
                            border.width: 1
                            border.color: system.mid
                        }
                        Rectangle {
                            width: 46
                            height: 24
                            radius: 5
                            color: system.accent
                            border.width: 1
                            border.color: system.mid
                        }
                    }

                    Label {
                        text: "window · base · button · highlight · accent"
                        color: system.placeholderText
                        font.pixelSize: 10
                    }

                    Row {
                        spacing: 12

                        Rectangle {
                            width: 190
                            height: 32
                            radius: 6
                            color: system.alternateBase
                            border.width: 1
                            border.color: system.mid

                            TextInput {
                                id: rawInput
                                anchors.fill: parent
                                anchors.margins: 8
                                placeholderText: "Raw TextInput"
                                color: system.text
                                font.pixelSize: 12
                            }
                        }

                        Label {
                            width: primitivesColumn.width - 202
                            height: 32
                            text: rawInput.text.length > 0 ? "TextInput: " + rawInput.text : "Plain QtQuick.TextInput"
                            color: system.placeholderText
                            verticalAlignment: Text.AlignVCenter
                            elide: Text.ElideRight
                        }
                    }
                }
            }
        }

        // ---------------------------------------------------------------------
        // Selection, range and multiline controls
        // ---------------------------------------------------------------------
        Row {
            id: extraRow
            width: parent.width
            height: 290
            spacing: 18

            Rectangle {
                width: (extraRow.width - 18) / 2
                height: extraRow.height
                radius: 16
                color: system.base
                border.width: 1
                border.color: window.emphasize ? system.accent : system.mid

                Column {
                    anchors.fill: parent
                    anchors.margins: 22
                    spacing: 10

                    Label {
                        text: "Selection controls"
                        font.pixelSize: 20
                        font.bold: true
                    }
                    Label {
                        width: parent.width
                        text: "RadioButton groups are mutually exclusive within their parent, and Switch toggles on and off."
                        color: system.placeholderText
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                    Row {
                        spacing: 14

                        RadioButton {
                            text: "Small"
                            checked: window.sizeChoice === 0
                            onToggled: if (checked) window.sizeChoice = 0
                        }
                        RadioButton {
                            text: "Medium"
                            checked: window.sizeChoice === 1
                            onToggled: if (checked) window.sizeChoice = 1
                        }
                        RadioButton {
                            text: "Large"
                            checked: window.sizeChoice === 2
                            onToggled: if (checked) window.sizeChoice = 2
                        }
                    }
                    Label {
                        text: window.sizeChoice === 0 ? "Selected size: Small" : (window.sizeChoice === 1 ? "Selected size: Medium" : "Selected size: Large")
                        color: system.placeholderText
                        font.pixelSize: 12
                    }
                    Row {
                        spacing: 12

                        Switch {
                            id: notificationSwitch
                            text: "Notifications"
                            checked: window.notifications
                            onToggled: window.notifications = checked
                        }
                        Label {
                            height: 32
                            text: window.notifications ? "Enabled" : "Muted"
                            color: system.placeholderText
                            verticalAlignment: Text.AlignVCenter
                        }
                    }
                }
            }

            Rectangle {
                width: (extraRow.width - 18) / 2
                height: extraRow.height
                radius: 16
                color: system.base
                border.width: 1
                border.color: system.mid

                Column {
                    anchors.fill: parent
                    anchors.margins: 22
                    spacing: 10

                    Label {
                        text: "Range and text controls"
                        font.pixelSize: 20
                        font.bold: true
                    }
                    Label {
                        width: parent.width
                        text: "Slider, ProgressBar, TextArea and RoundButton complete the embedded control set."
                        color: system.placeholderText
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                    Row {
                        spacing: 10

                        RoundButton {
                            text: "−"
                            onClicked: volumeSlider.value = Math.max(0, volumeSlider.value - 0.1)
                        }
                        Slider {
                            id: volumeSlider
                            width: 180
                            from: 0
                            to: 1
                            stepSize: 0.05
                            value: 0.5
                        }
                        RoundButton {
                            text: "+"
                            onClicked: volumeSlider.value = Math.min(1, volumeSlider.value + 0.1)
                        }
                        Label {
                            height: 40
                            text: Math.round(volumeSlider.value * 100) + "%"
                            color: system.placeholderText
                            verticalAlignment: Text.AlignVCenter
                        }
                    }
                    ProgressBar {
                        width: parent.width
                        from: 0
                        to: 1
                        value: volumeSlider.value
                    }
                    TextArea {
                        id: notesArea
                        width: parent.width
                        height: 64
                        placeholderText: "Type a message…"
                    }
                    Label {
                        width: parent.width
                        text: notesArea.text.length > 0 ? "Message: " + notesArea.text : "Plain TextArea binds to its text property"
                        color: system.placeholderText
                        font.pixelSize: 11
                        elide: Text.ElideRight
                    }
                }
            }
        }

        // ---------------------------------------------------------------------
        // Grid + Repeater
        // ---------------------------------------------------------------------
        Rectangle {
            id: gridCard
            width: parent.width
            height: 190
            radius: 16
            color: system.base
            border.width: 1
            border.color: system.mid

            Label {
                x: 20
                y: 14
                text: "Grid + Repeater"
                font.pixelSize: 20
                font.bold: true
            }
            Label {
                x: 20
                y: 41
                text: "Hover and click cells; the accent border follows the Emphasize toggle above."
                color: system.placeholderText
                font.pixelSize: 12
            }

            Grid {
                id: tileGrid
                x: 20
                y: 68
                width: parent.width - 40
                columns: 4
                spacing: 10

                Repeater {
                    model: 8
                    delegate: Rectangle {
                        id: cell
                        width: (tileGrid.width - 30) / 4
                        height: 46
                        radius: 10
                        color: cellMouse.containsMouse ? system.midlight : (index % 2 === 0 ? system.base : system.alternateBase)
                        border.width: 1
                        border.color: window.emphasize || cellMouse.containsMouse ? system.accent : system.mid

                        Label {
                            anchors.centerIn: parent
                            text: window.selectedCell === index ? "cell " + index + " ✓" : "cell " + index
                            color: system.text
                            font.pixelSize: 12
                        }

                        MouseArea {
                            id: cellMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: window.selectedCell = index
                        }
                    }
                }
            }
        }

        // ---------------------------------------------------------------------
        // Footer
        // ---------------------------------------------------------------------
        Rectangle {
            width: parent.width
            height: 44
            radius: 12
            color: system.alternateBase
            border.width: 1
            border.color: system.mid

            Label {
                anchors.centerIn: parent
                text: "Rendered by qmlrs · SystemPalette + Control.palette · " + (window.emphasize ? "accent on" : "accent off")
                color: system.placeholderText
                font.pixelSize: 12
            }
        }
    }
}
