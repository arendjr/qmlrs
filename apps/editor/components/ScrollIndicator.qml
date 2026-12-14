import QtQuick 2.15

// Thin application-level scrollbar for a Flickable.  QtQuick.Controls owns the
// real ScrollBar type, so the editor keeps its own minimal indicator.  The
// root is anchored to the flickable (anchors resolve through layout geometry,
// unlike x/y properties of anchored items) and the thumb follows contentY.
// The owning panel supplies `hovered`; the thumb fades out when the pointer is
// outside the flickable.
Item {
    id: root

    property var flickable: null
    property var palette: null
    property bool hovered: false

    width: 4
    visible: root.flickable !== null && root.flickable.contentHeight > root.flickable.height + 0.5
    opacity: root.hovered ? 1.0 : 0.0
    anchors.top: root.flickable !== null ? root.flickable.top : null
    anchors.bottom: root.flickable !== null ? root.flickable.bottom : null
    anchors.right: root.flickable !== null ? root.flickable.right : null
    anchors.rightMargin: 4

    Behavior on opacity {
        NumberAnimation {
            duration: 160
            easing: Easing.OutCubic
        }
    }

    Rectangle {
        width: parent.width
        radius: 2
        color: root.palette !== null ? root.palette.borderStrong : "#888888"
        height: root.flickable !== null && root.visible ? Math.max(26, root.flickable.height * root.flickable.height / root.flickable.contentHeight) : 0
        y: root.flickable !== null ? (root.flickable.height - height) * (root.flickable.contentY / Math.max(1, root.flickable.contentHeight - root.flickable.height)) : 0
    }
}
