import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style modal dialog.  The root geometry is the dialog box; a sibling
// overlay covers the parent window while the dialog is visible.
Control {
    id: root

    property string title: ""
    property bool modal: true

    visible: false
    z: 1000
    implicitWidth: 320
    implicitHeight: 200
    leftPadding: 20
    rightPadding: 20
    topPadding: 16
    bottomPadding: 16

    x: parent ? (parent.width - width) / 2 : 0
    y: parent ? (parent.height - height) / 2 : 0

    signal accepted
    signal rejected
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

    function accept() {
        root.close();
        root.accepted();
    }

    function reject() {
        root.close();
        root.rejected();
    }

    Rectangle {
        id: overlay
        x: -root.x
        y: -root.y
        width: root.parent ? root.parent.width : 0
        height: root.parent ? root.parent.height : 0
        color: "#99000000"
        visible: root.modal && root.visible

        MouseArea {
            anchors.fill: parent
        }
    }

    Rectangle {
        id: background
        x: 0
        y: 0
        width: root.width > 0 ? root.width : root.implicitWidth
        height: root.height > 0 ? root.height : root.implicitHeight
        radius: 8
        color: root.palette.window
        border.width: 1
        border.color: root.palette.mid
    }

    Text {
        id: titleLabel
        x: root.leftPadding
        y: root.topPadding
        width: parent.width - root.leftPadding - root.rightPadding
        height: root.title.length > 0 ? 24 : 0
        text: root.title
        visible: root.title.length > 0
        color: root.palette.windowText
        font.family: root.font.family
        font.pixelSize: root.font.pixelSize + 1
        font.bold: true
        font.italic: root.font.italic
        font.weight: root.font.weight
        font.letterSpacing: root.font.letterSpacing
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    Rectangle {
        id: separator
        x: root.leftPadding
        y: root.topPadding + 28
        width: Math.max(0, (root.width > 0 ? root.width : root.implicitWidth) - root.leftPadding - root.rightPadding)
        height: 1
        color: root.palette.mid
        visible: root.title.length > 0
    }
}
