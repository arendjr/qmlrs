import QtQuick 2.15
import QtQuick.Controls 2.15

// Horizontal separator for Menu.
Control {
    id: root

    implicitWidth: 160
    implicitHeight: 9
    height: 9

    Rectangle {
        x: 8
        y: 4
        width: Math.max(0, parent.width - 16)
        height: 1
        color: root.palette.mid
    }
}
