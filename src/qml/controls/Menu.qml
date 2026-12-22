import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style menu popup.  MenuItem and MenuSeparator children are laid out
// vertically; open() and close() control visibility.
Control {
    id: root

    property string title: ""
    property bool modal: false
    property real menuHeight: 0

    visible: false
    z: 1000
    leftPadding: 4
    rightPadding: 4
    topPadding: 4
    bottomPadding: 4

    implicitWidth: 224
    implicitHeight: root.menuHeight

    signal opened
    signal closed
    signal aboutToShow
    signal aboutToHide

    function open() {
        root.aboutToShow();
        root.visible = true;
        root.opened();
    }

    function close() {
        root.aboutToHide();
        root.visible = false;
        root.closed();
    }

    function layoutItems() {
        const menuWidth = root.width > 0 ? root.width : root.implicitWidth;
        const kids = root.children;
        let cursor = root.topPadding;
        let widest = 0;
        for (let index = 0; index < kids.length; index += 1) {
            const child = kids[index];
            if (!child || child.type !== "Control")
                continue;
            const height = child.height > 0 ? child.height : (child.implicitHeight > 0 ? child.implicitHeight : 28);
            child.x = root.leftPadding;
            child.y = cursor;
            child.width = Math.max(0, menuWidth - root.leftPadding - root.rightPadding);
            cursor += height;
            if (child.implicitWidth > widest)
                widest = child.implicitWidth;
        }
        root.menuHeight = cursor + root.bottomPadding;
        if (root.width <= 0 && widest + root.leftPadding + root.rightPadding > root.implicitWidth)
            root.implicitWidth = widest + root.leftPadding + root.rightPadding;
    }

    onWidthChanged: root.layoutItems()
    onVisibleChanged: {
        if (root.visible)
            root.layoutItems();
    }
    Component.onCompleted: root.layoutItems()

    Rectangle {
        id: background
        anchors.fill: parent
        radius: 4
        color: root.palette.window
        border.width: 1
        border.color: root.palette.mid
    }
}
