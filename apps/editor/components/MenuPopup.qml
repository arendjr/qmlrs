import QtQuick 2.15
import "Theme.js" as Theme

// Drop-down menu used by the editor's menu bar.
Rectangle {
    id: menu

    property var items: []
    property var palette: Theme.dark
    property var checkedActions: []
    property string currentAction: ""

    signal triggered

    width: 224
    height: menuColumn.implicitHeight + 8
    radius: 4
    color: menu.palette.menuPopup
    border.width: 1
    border.color: menu.palette.borderStrong

    Column {
        id: menuColumn
        x: 4
        y: 4
        width: parent.width - 8
        spacing: 0

        Repeater {
            // Delegate trees are only needed once a menu is opened; keeping
            // them out of the startup path keeps application launch fast.
            model: menu.visible ? menu.items : []

            delegate: MenuEntry {
                width: menuColumn.width
                row: modelData
                checked: menu.checkedActions.indexOf(modelData.action) >= 0
                palette: menu.palette
                onTriggered: {
                    menu.currentAction = modelData.action;
                    menu.triggered();
                }
            }
        }
    }
}
