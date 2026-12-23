import QtQuick 2.15
import QtQuick.Controls 2.15

// Single-line text field wrapping the built-in TextInput item.
Control {
    id: root

    property string text: ""
    property string placeholderText: ""
    property bool readOnly: false
    property int echoMode: 0
    property int horizontalAlignment: 0
    property int verticalAlignment: 0x80
    property bool selectByMouse: true
    property bool hovered: false

    signal accepted
    signal rejected
    signal editingFinished

    leftPadding: 8
    rightPadding: 8
    topPadding: 6
    bottomPadding: 6

    implicitWidth: Math.max(120, input.implicitWidth + root.leftPadding + root.rightPadding)
    implicitHeight: Math.max(32, input.implicitHeight + root.topPadding + root.bottomPadding)

    onTextChanged: {
        if (input.text !== root.text)
            input.text = root.text;
    }

    function clear() {
        root.text = "";
    }

    function copy() {
        input.copy();
    }

    function cut() {
        input.cut();
    }

    function paste() {
        input.paste();
    }

    function selectAll() {
        input.selectionStart = 0;
        input.selectionEnd = root.text.length;
        input.selectedText = root.text;
        input.cursorPosition = root.text.length;
    }

    Rectangle {
        id: background
        anchors.fill: parent
        radius: 5
        border.width: 1
        border.color: input.activeFocus ? root.palette.accent : root.palette.mid
        color: root.enabled ? root.palette.base : root.palette.window
    }

    TextInput {
        id: input
        anchors.fill: parent
        anchors.leftMargin: root.leftPadding
        anchors.rightMargin: root.rightPadding
        anchors.topMargin: root.topPadding
        anchors.bottomMargin: root.bottomPadding
        placeholderText: root.placeholderText
        readOnly: root.readOnly
        echoMode: root.echoMode
        horizontalAlignment: root.horizontalAlignment
        verticalAlignment: root.verticalAlignment
        selectByMouse: root.selectByMouse
        font.family: root.font.family
        font.pixelSize: root.font.pixelSize
        font.bold: root.font.bold
        font.italic: root.font.italic
        color: root.enabled ? root.palette.text : root.palette.placeholderText
        selectionColor: root.palette.highlight
        onTextChanged: {
            if (root.text !== input.text)
                root.text = input.text;
        }
        onAccepted: root.accepted()
        onActiveFocusChanged: {
            if (!activeFocus)
                root.editingFinished();
        }
    }
}
