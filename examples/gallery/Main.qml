import QtQuick 2.15
import QtQuick.Window 2.15
import QtQuick.Controls 2.15

Window {
    id: window
    width: 1120
    height: 820
    visible: true
    title: "qmlrs — Controls gallery"
    color: system.window

    property int clicks: 0
    property bool emphasize: false
    property string name: ""
    property int selectedCell: -1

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
                        text: "Label, Button, CheckBox and TextField are embedded QtQuick.Controls. They read Control.palette and Control.font, so they follow the same theme as SystemPalette."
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
                            cursorShape: 13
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
