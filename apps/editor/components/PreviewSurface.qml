import QtQuick 2.15
import QtQuick.Controls 2.15
import "Theme.js" as Theme

Rectangle {
    id: root

    property string source: ""
    property string errorText: ""
    property string emptyText: "Preview will appear here"
    property var palette: Theme.dark
    property int previewWidth: 0
    property int previewHeight: 0
    property var selectionBounds: []
    property var hoverBounds: []
    property string selectionLabel: ""
    property real zoom: 1.0

    signal selected(real sceneX, real sceneY)
    signal hovered(real sceneX, real sceneY)
    signal hoverCleared

    function updateHover(pointerX, pointerY) {
        if (root.previewWidth <= 0 || root.errorText.length > 0)
            return;
        const sceneX = (pointerX - stage.offsetX) / stage.drawScale;
        const sceneY = (pointerY - stage.offsetY) / stage.drawScale;
        if (sceneX >= 0 && sceneY >= 0 && sceneX <= root.previewWidth && sceneY <= root.previewHeight)
            root.hovered(sceneX, sceneY);
        else
            root.hoverCleared();
    }

    radius: 6
    color: root.palette.panelAlt
    border.width: 1
    border.color: root.errorText.length > 0 ? root.palette.red : root.palette.border
    clip: true

    Item {
        id: stage
        anchors.fill: parent
        anchors.margins: 8

        property real fitScale: Math.min(width / Math.max(1, root.previewWidth), height / Math.max(1, root.previewHeight))
        property real drawScale: fitScale * Math.max(0.01, root.zoom)
        property real drawWidth: root.previewWidth * drawScale
        property real drawHeight: root.previewHeight * drawScale
        property real offsetX: (width - drawWidth) / 2
        property real offsetY: (height - drawHeight) / 2

        Image {
            x: stage.offsetX
            y: stage.offsetY
            width: stage.drawWidth
            height: stage.drawHeight
            source: root.source
            fillMode: Image.PreserveAspectFit
            visible: root.source.length > 0 && root.errorText.length === 0 && root.previewWidth > 0
        }

        Rectangle {
            x: stage.offsetX + root.hoverBounds[0] * stage.drawScale
            y: stage.offsetY + root.hoverBounds[1] * stage.drawScale
            width: root.hoverBounds[2] * stage.drawScale
            height: root.hoverBounds[3] * stage.drawScale
            color: "#204c8dd8"
            border.width: 2
            border.color: root.palette.accent
            visible: root.hoverBounds.length >= 4 && root.hoverBounds[2] > 0 && root.hoverBounds[3] > 0 && root.previewWidth > 0 && root.errorText.length === 0
        }

        Rectangle {
            x: stage.offsetX + root.selectionBounds[0] * stage.drawScale
            y: stage.offsetY + root.selectionBounds[1] * stage.drawScale
            width: root.selectionBounds[2] * stage.drawScale
            height: root.selectionBounds[3] * stage.drawScale
            color: "#00000000"
            border.width: 1
            border.color: root.palette.accent
            visible: root.selectionBounds.length >= 4 && root.selectionBounds[2] > 0 && root.selectionBounds[3] > 0 && root.previewWidth > 0 && root.errorText.length === 0

            Rectangle {
                x: -3
                y: -3
                width: 6
                height: 6
                radius: 3
                color: root.palette.accent
            }
            Rectangle {
                x: parent.width - 3
                y: parent.height - 3
                width: 6
                height: 6
                radius: 3
                color: root.palette.accent
            }
        }

        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: 2
            onPositionChanged: root.updateHover(mouseX, mouseY)
            onExited: root.hoverCleared()
            onClicked: {
                if (root.previewWidth <= 0 || root.errorText.length > 0)
                    return;
                const sceneX = (mouseX - stage.offsetX) / stage.drawScale;
                const sceneY = (mouseY - stage.offsetY) / stage.drawScale;
                if (sceneX >= 0 && sceneY >= 0 && sceneX <= root.previewWidth && sceneY <= root.previewHeight)
                    root.selected(sceneX, sceneY);
            }
        }

        Text {
            anchors.fill: parent
            anchors.margins: 12
            text: root.errorText
            visible: root.errorText.length > 0
            color: root.palette.red
            font.pixelSize: 11
            wrapMode: Text.WordWrap
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }

        Text {
            anchors.centerIn: parent
            text: root.emptyText
            visible: root.source.length === 0 && root.errorText.length === 0
            color: root.palette.faint
            font.pixelSize: 11
        }

        Rectangle {
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.rightMargin: 6
            anchors.bottomMargin: 6
            width: zoomLabel.width + 14
            height: 20
            radius: 4
            color: root.palette.panelRaised
            border.width: 1
            border.color: root.palette.border
            visible: root.source.length > 0 && root.errorText.length === 0 && root.previewWidth > 0

            Text {
                id: zoomLabel
                anchors.centerIn: parent
                text: Math.round(root.zoom * 100) + "%"
                color: root.palette.muted
                font.pixelSize: 9
            }
        }
    }
}
