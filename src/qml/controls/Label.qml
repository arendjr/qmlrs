import QtQuick 2.15
import QtQuick.Controls 2.15

// Styled text label backed by QtQuick.Controls' Label API.
Control {
    id: root

    property string text: ""
    property color color: root.enabled ? root.palette.windowText : root.palette.placeholderText
    property int horizontalAlignment: 0
    property int verticalAlignment: 0
    property int wrapMode: 0
    property int elide: 0
    property int textFormat: 0
    property real lineHeight: 1.0

    implicitWidth: content.implicitWidth + root.leftPadding + root.rightPadding
    implicitHeight: content.implicitHeight + root.topPadding + root.bottomPadding

    Text {
        id: content
        x: root.leftPadding
        y: root.topPadding
        width: Math.max(0, root.width - root.leftPadding - root.rightPadding)
        height: Math.max(0, root.height - root.topPadding - root.bottomPadding)
        text: root.text
        color: root.color
        font.family: root.font.family
        font.pixelSize: root.font.pixelSize
        font.bold: root.font.bold
        font.italic: root.font.italic
        font.weight: root.font.weight
        font.letterSpacing: root.font.letterSpacing
        horizontalAlignment: root.horizontalAlignment
        verticalAlignment: root.verticalAlignment
        wrapMode: root.wrapMode
        elide: root.elide
        textFormat: root.textFormat
        lineHeight: root.lineHeight
    }
}
