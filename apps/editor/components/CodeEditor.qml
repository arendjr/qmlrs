import QtQuick 2.15
import QtQuick.Controls 2.15
import "Theme.js" as Theme

Rectangle {
    id: root

    property real scrollY: flick.contentY
    property string lineNumbers: "1"
    property real lineHeight: 17.5
    property int lineCount: 1
    property int textLength: 0
    property int cursorLine: 1
    property int cursorColumn: 1
    property string language: "qml"
    property var palette: Theme.dark

    signal edited

    clip: true
    color: palette.editor
    radius: 6
    border.width: 1
    border.color: palette.border

    function countLines(value) {
        let count = 1;
        let index = value.indexOf("\n");
        while (index >= 0) {
            count += 1;
            index = value.indexOf("\n", index + 1);
        }
        return count;
    }

    function refreshLineNumbers(value) {
        const text = value === undefined ? input.text : value;
        const count = countLines(text);
        if (count === root.lineCount && root.lineNumbers.length > 0)
            return;
        root.lineCount = count;
        let result = "1";
        for (let index = 2; index <= count; index += 1) {
            result += "\n" + index;
        }
        root.lineNumbers = result;
    }

    function updateCursorInfo(value) {
        const text = value === undefined ? input.text : value;
        const position = Math.max(0, Math.min(input.cursorPosition, text.length));
        const before = text.substring(0, position);
        let line = 1;
        let lineStart = 0;
        let index = before.indexOf("\n");
        while (index >= 0) {
            line += 1;
            lineStart = index + 1;
            index = before.indexOf("\n", index + 1);
        }
        root.cursorLine = line;
        root.cursorColumn = position - lineStart + 1;
    }

    function ensureCursorVisible() {
        if (!input.activeFocus)
            return;
        const visible = Math.max(1, Math.floor(root.height / root.lineHeight));
        const line = root.cursorLine - 1;
        const top = Math.floor(flick.contentY / root.lineHeight);
        let target = flick.contentY;
        if (line < top) {
            target = line * root.lineHeight;
        } else if (line >= top + visible) {
            target = (line - visible + 1) * root.lineHeight;
        }
        const maxScroll = Math.max(0, (root.lineCount + 1) * root.lineHeight - root.height);
        flick.contentY = Math.max(0, Math.min(target, maxScroll));
    }

    function loadText(value) {
        input.text = value;
        flick.contentY = 0;
        input.cursorPosition = 0;
        root.lineCount = 0;
        root.textLength = value.length;
        root.refreshLineNumbers();
        root.updateCursorInfo();
    }

    function content() {
        return input.text;
    }

    function insertAtCursor(value) {
        const current = input.text;
        let start = input.selectionStart;
        let end = input.selectionEnd;
        if (start < 0 || end < 0) {
            start = input.cursorPosition;
            end = start;
        }
        start = Math.max(0, Math.min(start, current.length));
        end = Math.max(start, Math.min(end, current.length));
        const next = current.substring(0, start) + value + current.substring(end);
        input.text = next;
        input.cursorPosition = start + value.length;
        root.refreshLineNumbers();
        root.updateCursorInfo();
        root.edited();
    }

    // Fixed line-number gutter background.  The line numbers themselves live
    // inside the Flickable so they scroll with the text.
    Rectangle {
        x: 0
        y: 0
        width: 44
        height: parent.height
        color: root.palette.gutter
        border.width: 0
    }

    Flickable {
        id: flick
        x: 0
        y: 0
        width: root.width
        height: root.height
        contentWidth: width
        contentHeight: Math.max(root.height, (root.lineCount + 1) * root.lineHeight)
        clip: true
        interactive: true

        // Current-line highlight.
        Rectangle {
            x: 44
            y: (root.cursorLine - 1) * root.lineHeight
            width: root.width - 44
            height: root.lineHeight
            color: root.palette.hover
            opacity: input.activeFocus ? 0.55 : 0.25
            visible: root.height > 0
        }

        Text {
            x: 8
            y: 0
            width: 30
            height: flick.contentHeight
            text: root.lineNumbers
            color: root.palette.faint
            font.family: "monospace"
            font.pixelSize: 14
            horizontalAlignment: Text.AlignRight
            lineHeight: 1.0
        }

        TextEdit {
            id: input
            x: 54
            y: 0
            width: root.width - 64
            height: flick.contentHeight
            color: root.palette.text
            selectionColor: root.palette.editorSelection
            font.family: "monospace"
            font.pixelSize: 14
            cursorVisible: activeFocus
            selectByMouse: true

            onTextChanged: {
                const value = input.text;
                const length = value.length;
                const delta = length - root.textLength;
                let linesChanged = delta !== 1 && delta !== -1;
                if (!linesChanged && delta === 1) {
                    const probe = Math.max(0, Math.min(input.cursorPosition - 1, length - 1));
                    linesChanged = value.charAt(probe) === "\n";
                }
                if (linesChanged)
                    root.refreshLineNumbers(value);
                root.textLength = length;
                root.updateCursorInfo(value);
                root.edited();
            }

            onCursorPositionChanged: {
                root.updateCursorInfo();
                root.ensureCursorVisible();
            }
        }
    }

    Rectangle {
        x: 44
        y: 0
        width: 1
        height: parent.height
        color: root.palette.border
    }

    // Syntax highlighting is an editor feature, implemented as a custom Rust
    // QML component in components.rs and rendered as a rich-text overlay.  It
    // stays in viewport coordinates (outside the Flickable) so scrolling never
    // moves its clip rectangle; the overlay applies `scrollY` to the text it
    // emits for the visible lines.
    SyntaxOverlay {
        x: 54
        y: 0
        width: root.width - 64
        height: root.height
        clip: true
        language: root.language
        source: input.text
        scrollY: flick.contentY
        lineHeight: root.lineHeight
        fontFamily: input.font.family
        fontSize: input.font.pixelSize
        palette: root.palette
    }

    ScrollBar {
        id: scrollBar
        x: root.width - 8
        y: 2
        width: 4
        height: root.height - 4
        orientation: Qt.Vertical
        policy: ScrollBar.AsNeeded
        interactive: false
        active: true
        size: root.height / Math.max(root.height, flick.contentHeight)
        position: flick.contentY / Math.max(root.height, flick.contentHeight)
        palette: root.palette
    }

    Component.onCompleted: root.refreshLineNumbers()
}
