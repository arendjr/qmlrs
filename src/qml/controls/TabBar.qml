import QtQuick 2.15
import QtQuick.Controls 2.15

// Basic-style tab bar.  TabButton children are laid out horizontally and
// share a single currentIndex.
Control {
    id: root

    property int currentIndex: 0
    property int count: 0
    property real contentWidth: 0
    property real contentHeight: 0

    leftPadding: 0
    rightPadding: 0
    topPadding: 0
    bottomPadding: 0

    implicitWidth: root.contentWidth
    implicitHeight: root.contentHeight

    function tabChildren() {
        const result = [];
        const kids = root.children;
        for (let index = 0; index < kids.length; index += 1) {
            const child = kids[index];
            if (child && child.type === "Control" && child.index !== undefined)
                result.push(child);
        }
        return result;
    }

    function layoutTabs() {
        const tabs = root.tabChildren();
        root.count = tabs.length;
        let totalWidth = 0;
        let maxHeight = 0;
        for (let index = 0; index < tabs.length; index += 1) {
            const tab = tabs[index];
            const width = tab.implicitWidth > 0 ? tab.implicitWidth : 80;
            const height = tab.implicitHeight > 0 ? tab.implicitHeight : 36;
            totalWidth += width + (index > 0 ? root.spacing : 0);
            if (height > maxHeight)
                maxHeight = height;
        }
        root.contentWidth = totalWidth;
        root.contentHeight = maxHeight;
        const explicitWidth = root.width > 0;
        const available = explicitWidth ? root.width : totalWidth;
        let cursor = 0;
        for (let index = 0; index < tabs.length; index += 1) {
            const tab = tabs[index];
            tab.tabBar = root;
            tab.index = index;
            tab.y = 0;
            if (explicitWidth) {
                const width = available / tabs.length;
                tab.x = index * width;
                tab.width = Math.max(0, width - root.spacing);
            } else {
                tab.x = cursor;
                tab.width = tab.implicitWidth > 0 ? tab.implicitWidth : 80;
                cursor += tab.width + root.spacing;
            }
            if (root.height > 0)
                tab.height = root.height;
            else if (tab.height <= 0)
                tab.height = tab.implicitHeight > 0 ? tab.implicitHeight : 36;
        }
        if (tabs.length === 0)
            root.currentIndex = 0;
        else if (root.currentIndex < 0)
            root.currentIndex = 0;
        else if (root.currentIndex >= tabs.length)
            root.currentIndex = tabs.length - 1;
    }

    function activateTab(index) {
        if (index < 0 || index >= root.count)
            return;
        if (root.currentIndex !== index)
            root.currentIndex = index;
    }

    function incrementCurrentIndex() {
        root.activateTab(root.currentIndex + 1);
    }

    function decrementCurrentIndex() {
        root.activateTab(root.currentIndex - 1);
    }

    onWidthChanged: root.layoutTabs()
    onHeightChanged: root.layoutTabs()
    onSpacingChanged: root.layoutTabs()
    Component.onCompleted: root.layoutTabs()
}
