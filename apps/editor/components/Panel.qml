import QtQuick 2.15
import "Theme.js" as Theme

Rectangle {
    id: root

    property string title: ""
    property string hint: ""
    property var palette: Theme.dark
    property var tabs: []
    property int activeTab: 0
    property int tabWidth: 104

    signal tabClicked(int index)

    radius: 8
    color: palette.panel
    border.width: 1
    border.color: palette.border
    clip: true

    Rectangle {
        x: 0
        y: 0
        width: parent.width
        height: 46
        color: palette.panelRaised
    }

    // Panels without tabs keep the classic title/hint header.
    Text {
        x: 14
        y: 7
        width: parent.width - 28
        height: 16
        visible: root.tabs.length === 0
        text: root.title.toUpperCase()
        color: root.palette.muted
        font.pixelSize: 10
        font.bold: true
        font.letterSpacing: 1.4
        elide: Text.ElideRight
    }

    Text {
        x: 14
        y: 25
        width: parent.width - 28
        height: 15
        visible: root.tabs.length === 0
        text: root.hint
        color: root.palette.faint
        font.pixelSize: 10
        elide: Text.ElideRight
    }

    Rectangle {
        x: 0
        y: 45
        width: parent.width
        height: 1
        color: palette.border
    }

    Row {
        width: Math.min(parent.width, root.tabs.length * root.tabWidth)
        height: 46
        visible: root.tabs.length > 0

        Repeater {
            model: root.tabs

            delegate: Rectangle {
                width: root.tabWidth
                height: 46
                color: index === root.activeTab ? root.palette.panel : root.palette.panelRaised

                Rectangle {
                    x: 0
                    y: 0
                    width: parent.width
                    height: 2
                    color: root.palette.accent
                    visible: index === root.activeTab
                }

                Rectangle {
                    x: 0
                    y: parent.height - 1
                    width: parent.width
                    height: 1
                    color: root.palette.border
                    visible: index !== root.activeTab
                }

                Text {
                    anchors.centerIn: parent
                    text: modelData
                    color: index === root.activeTab ? root.palette.text : root.palette.muted
                    font.pixelSize: 11
                    font.bold: index === root.activeTab
                }

                MouseArea {
                    anchors.fill: parent
                    cursorShape: 13
                    onClicked: root.tabClicked(index)
                }
            }
        }
    }

    Text {
        x: Math.min(parent.width - 28, root.tabs.length * root.tabWidth + 12)
        y: 0
        width: parent.width - x - 14
        height: 46
        visible: root.tabs.length > 0
        text: root.hint
        color: root.palette.faint
        font.pixelSize: 10
        horizontalAlignment: Text.AlignRight
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
}
