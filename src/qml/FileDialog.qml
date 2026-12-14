import QtQuick 2.15

// Runtime-provided FileDialog.
//
// This component is embedded in the qmlrs binary and is available without an
// import path.  It is intentionally self-contained so any QML project can use
// `FileDialog { }` even when it does not ship its own dialog components.
Item {
    id: root

    anchors.fill: parent
    visible: false
    z: 1000
    clip: true

    property int fileMode: 0
    property string title: "Open File"
    property string folder: ""
    property var nameFilters: []
    property string selectedFile: ""
    property string fileName: ""
    property var entries: []
    property int selectedIndex: -1
    property bool saveMode: fileMode === 2

    signal accepted
    signal rejected

    function refresh() {
        if (root.folder.length === 0)
            root.folder = __qmlFileSystem.currentDirectory();
        root.entries = __qmlFileSystem.list(root.folder);
        root.selectedIndex = -1;
    }

    function openNative() {
        if (!__qmlFileSystem.nativeDialogs)
            return false;
        const result = root.saveMode ? __qmlFileSystem.nativeSaveFile(root.title, root.folder, root.fileName) : __qmlFileSystem.nativeOpenFile(root.title, root.folder);
        if (result.status === "unavailable")
            return false;
        if (result.status === "selected" && result.path.length > 0) {
            root.selectedFile = result.path;
            root.fileName = __qmlFileSystem.fileName(result.path);
            root.folder = __qmlFileSystem.parent(result.path);
            root.visible = false;
            root.accepted();
        } else {
            root.visible = false;
            root.rejected();
        }
        return true;
    }

    function open() {
        root.selectedFile = "";
        if (root.openNative())
            return;
        root.visible = true;
        root.refresh();
        fileNameInput.text = root.fileName;
    }

    function close() {
        root.visible = false;
    }

    function reject() {
        root.visible = false;
        root.rejected();
    }

    function goUp() {
        const parent = __qmlFileSystem.parent(root.folder);
        if (parent.length > 0 && parent !== root.folder) {
            root.folder = parent;
            root.refresh();
        }
    }

    function activate(index, entry) {
        if (entry.isDir) {
            root.folder = entry.path;
            root.refresh();
            return;
        }
        root.selectedIndex = index;
        root.fileName = entry.name;
        fileNameInput.text = entry.name;
    }

    function accept() {
        const name = root.fileName;
        if (name.length === 0)
            return;
        const path = __qmlFileSystem.join(root.folder, name);
        if (!root.saveMode && __qmlFileSystem.isDirectory(path)) {
            root.folder = path;
            root.refresh();
            return;
        }
        root.selectedFile = path;
        root.visible = false;
        root.accepted();
    }

    Rectangle {
        anchors.fill: parent
        color: "#a6000000"
    }

    MouseArea {
        anchors.fill: parent
    }

    Rectangle {
        id: dialog
        anchors.centerIn: parent
        width: Math.min(parent.width - 72, 760)
        height: Math.min(parent.height - 72, 540)
        radius: 10
        color: "#171c24"
        border.width: 1
        border.color: "#2e3947"
        clip: true

        Rectangle {
            id: header
            x: 0
            y: 0
            width: parent.width
            height: 46
            radius: 10
            color: "#1d2530"

            Text {
                x: 18
                y: 0
                width: parent.width - 70
                height: 46
                text: root.title
                color: "#eef3fb"
                font.pixelSize: 14
                font.bold: true
                verticalAlignment: Text.AlignVCenter
                elide: Text.ElideRight
            }

            Rectangle {
                id: closeButton
                x: parent.width - 40
                y: 10
                width: 26
                height: 26
                radius: 6
                color: closeMouse.containsMouse ? "#333d4b" : "#00000000"

                Text {
                    anchors.centerIn: parent
                    text: "×"
                    color: "#aab6c8"
                    font.pixelSize: 17
                }
                MouseArea {
                    id: closeMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: root.reject()
                }
            }

            Rectangle {
                x: 0
                y: parent.height - 1
                width: parent.width
                height: 1
                color: "#2b3542"
            }
        }

        Rectangle {
            id: upButton
            x: 16
            y: 56
            width: 58
            height: 30
            radius: 6
            color: upMouse.containsMouse ? "#2a3a4f" : "#202a36"
            border.width: 1
            border.color: "#38465a"

            Text {
                anchors.centerIn: parent
                text: "Up"
                color: "#d7e1ef"
                font.pixelSize: 12
            }
            MouseArea {
                id: upMouse
                anchors.fill: parent
                hoverEnabled: true
                onClicked: root.goUp()
            }
        }

        Text {
            x: 86
            y: 56
            width: dialog.width - 102
            height: 30
            text: root.folder
            color: "#8e9bad"
            font.pixelSize: 12
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideMiddle
        }

        Rectangle {
            id: listFrame
            x: 16
            y: 94
            width: dialog.width - 32
            height: dialog.height - 188
            radius: 6
            color: "#11161d"
            border.width: 1
            border.color: "#2a3441"
            clip: true

            ListView {
                id: fileList
                anchors.fill: parent
                anchors.margins: 4
                model: root.entries
                clip: true
                spacing: 1

                delegate: Rectangle {
                    id: row
                    width: fileList.width
                    height: 30
                    radius: 4
                    color: root.selectedIndex === index ? "#24486d" : (rowMouse.containsMouse ? "#1b2530" : "#00000000")

                    Rectangle {
                        x: 10
                        y: 8
                        width: 15
                        height: 13
                        radius: 3
                        color: modelData.isDir ? "#5d8fc7" : "#3c4858"
                    }

                    Text {
                        x: 34
                        y: 0
                        width: parent.width - 120
                        height: 30
                        text: modelData.name
                        color: modelData.isDir ? "#dce7f7" : "#aab7c8"
                        font.pixelSize: 12
                        verticalAlignment: Text.AlignVCenter
                        elide: Text.ElideRight
                    }

                    Text {
                        x: parent.width - 82
                        y: 0
                        width: 70
                        height: 30
                        text: modelData.isDir ? "folder" : modelData.extension
                        color: "#637187"
                        font.pixelSize: 10
                        horizontalAlignment: Text.AlignRight
                        verticalAlignment: Text.AlignVCenter
                    }

                    MouseArea {
                        id: rowMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: root.activate(index, modelData)
                    }
                }
            }
        }

        Text {
            id: nameLabel
            x: 18
            y: dialog.height - 78
            width: 72
            height: 34
            text: root.saveMode ? "File name" : "Selected"
            color: "#7e8b9d"
            font.pixelSize: 11
            verticalAlignment: Text.AlignVCenter
        }

        Rectangle {
            x: 92
            y: dialog.height - 82
            width: dialog.width - 286
            height: 38
            radius: 6
            color: "#11161d"
            border.width: 1
            border.color: fileNameInput.activeFocus ? "#4d7fb8" : "#2a3441"

            TextInput {
                id: fileNameInput
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                readOnly: !root.saveMode
                color: root.saveMode ? "#e6edf8" : "#8e9bad"
                placeholderText: root.saveMode ? "Enter a file name" : "No file selected"
                font.pixelSize: 12
                verticalAlignment: Text.AlignVCenter
                onTextChanged: root.fileName = text
                onAccepted: root.accept()
            }
        }

        Rectangle {
            id: cancelButton
            x: dialog.width - 184
            y: dialog.height - 82
            width: 76
            height: 38
            radius: 6
            color: cancelMouse.containsMouse ? "#2a3544" : "#202a36"
            border.width: 1
            border.color: "#38465a"

            Text {
                anchors.centerIn: parent
                text: "Cancel"
                color: "#cfd9e7"
                font.pixelSize: 12
            }
            MouseArea {
                id: cancelMouse
                anchors.fill: parent
                hoverEnabled: true
                onClicked: root.reject()
            }
        }

        Rectangle {
            id: acceptButton
            x: dialog.width - 100
            y: dialog.height - 82
            width: 84
            height: 38
            radius: 6
            color: acceptMouse.containsMouse ? "#6d9fe0" : "#4d7fb8"

            Text {
                anchors.centerIn: parent
                text: root.saveMode ? "Save" : "Open"
                color: "#ffffff"
                font.pixelSize: 12
                font.bold: true
            }
            MouseArea {
                id: acceptMouse
                anchors.fill: parent
                hoverEnabled: true
                onClicked: root.accept()
            }
        }
    }
}
