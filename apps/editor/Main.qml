import QtQuick 2.15
import QtQuick.Window 2.15
import QtQuick.Controls 2.15
import "components/Theme.js" as Theme

Window {
    id: window
    width: 1360
    height: 860
    visible: true
    title: "qmlrs Studio" + (window.filePath.length > 0 ? " — " + window.filePath : "") + (window.dirty ? " •" : "")
    color: window.palette.background

    property bool darkMode: true
    property var palette: window.darkMode ? Theme.dark : Theme.light
    property string filePath: ""
    property var recentDocuments: studio.recentDocuments
    property bool dirty: false
    property bool showFps: true
    property bool basicExpanded: true
    property bool interactionExpanded: false
    property bool motionExpanded: false
    property string previewSource: studio.previewImage
    property string previewErrorText: studio.previewError
    property string previewWarningText: studio.previewWarning
    property bool previewReady: studio.previewAvailable
    property bool previewPending: studio.previewPending
    property string viewMode: "design"
    property int previewWidth: 0
    property int previewHeight: 0
    property real previewZoom: 1.0
    readonly property real previewZoomMinimum: 0.25
    readonly property real previewZoomMaximum: 4.0
    readonly property real previewZoomStep: 0.25
    property var selectionBounds: []
    property string selectedType: ""
    property string selectedId: ""
    property string selectedFile: ""
    property bool selectedEditable: false
    property var propertyRows: []
    property var customPropertyRows: []
    property var inheritedPropertyRows: []
    property int selectedIndex: -1
    property var hoverBounds: []
    property string hoverType: ""
    property var hierarchyRows: []
    property int hierarchyCount: 0
    property int selectionRevision: -1
    property int hoverRevision: -1
    property int hierarchyRevision: -1
    property real leftPanelWidth: 254
    property real hierarchyPanelHeight: 274
    property real rightPanelWidth: 300
    property string resizeMode: ""
    property bool resizing: window.resizeMode !== ""
    property real resizeGrabX: 0
    property real resizeGrabY: 0
    property string openMenu: ""
    property bool aboutOpen: false

    function syncPropertyGroups() {
        const rows = window.propertyRows;
        const custom = [];
        const inherited = [];
        if (rows) {
            for (var i = 0; i < rows.length; i++) {
                const row = rows[i];
                if (row && row.custom === true)
                    custom.push(row);
                else
                    inherited.push(row);
            }
        }
        window.customPropertyRows = custom;
        window.inheritedPropertyRows = inherited;
    }

    onPropertyRowsChanged: window.syncPropertyGroups()

    function toggleMenu(name) {
        window.openMenu = window.openMenu === name ? "" : name;
    }

    function closeMenu() {
        window.openMenu = "";
    }

    function syncMenuChecks() {
        if (designMenuItem.checked !== (window.viewMode === "design"))
            designMenuItem.checked = window.viewMode === "design";
        if (codeMenuItem.checked !== (window.viewMode === "code"))
            codeMenuItem.checked = window.viewMode === "code";
        if (fpsMenuItem.checked !== window.showFps)
            fpsMenuItem.checked = window.showFps;
        if (themeMenuItem.checked !== !window.darkMode)
            themeMenuItem.checked = !window.darkMode;
    }

    function resetLayout() {
        window.leftPanelWidth = 254;
        window.hierarchyPanelHeight = 274;
        window.rightPanelWidth = 300;
    }

    function zoomPreviewBy(delta) {
        const next = Math.max(window.previewZoomMinimum, Math.min(window.previewZoomMaximum, window.previewZoom + delta));
        window.previewZoom = Math.round(next * 100) / 100;
    }

    function zoomIn() {
        window.zoomPreviewBy(window.previewZoomStep);
    }

    function zoomOut() {
        window.zoomPreviewBy(-window.previewZoomStep);
    }

    function defaultZoom() {
        window.previewZoom = 1.0;
    }

    function runMenuAction(action) {
        window.openMenu = "";
        if (action === "new")
            window.newFile();
        else if (action === "open")
            window.showOpen();
        else if (action === "save")
            window.saveFile();
        else if (action === "saveAs")
            window.showSaveAs();
        else if (action === "quit")
            Qt.quit();
        else if (action === "design")
            window.viewMode = "design";
        else if (action === "code")
            window.viewMode = "code";
        else if (action === "fps")
            window.showFps = !window.showFps;
        else if (action === "theme")
            window.toggleTheme();
        else if (action === "zoomIn")
            window.zoomIn();
        else if (action === "zoomOut")
            window.zoomOut();
        else if (action === "defaultZoom")
            window.defaultZoom();
        else if (action === "resetLayout")
            window.resetLayout();
        else if (action === "about")
            window.aboutOpen = true;
        window.syncMenuChecks();
    }

    function beginResize(mode, grabX, grabY) {
        window.resizeMode = mode;
        window.resizeGrabX = grabX;
        window.resizeGrabY = grabY;
    }

    function endResize() {
        window.resizeMode = "";
    }

    function resizeBy(pointerX, pointerY) {
        const dx = pointerX - window.resizeGrabX;
        const dy = pointerY - window.resizeGrabY;
        const top = menuBar.height + 12;
        const bottom = window.height - statusBar.height - 12;
        const available = bottom - top;
        if (window.resizeMode === "left") {
            const maxWidth = Math.max(200, window.width - window.rightPanelWidth - 412);
            window.leftPanelWidth = Math.max(200, Math.min(maxWidth, window.leftPanelWidth + dx));
        } else if (window.resizeMode === "right") {
            const maxWidth = Math.max(240, Math.min(560, window.width - window.leftPanelWidth - 412));
            window.rightPanelWidth = Math.max(240, Math.min(maxWidth, window.rightPanelWidth - dx));
        } else if (window.resizeMode === "hierarchy") {
            const maxHeight = Math.max(120, available - 24 - 140);
            window.hierarchyPanelHeight = Math.max(120, Math.min(maxHeight, window.hierarchyPanelHeight + dy));
        }
    }

    function setRoot(path) {
        if (studio.setRoot(path)) {
            window.filePath = "";
        }
    }

    function openPath(path) {
        if (path.length === 0)
            return;
        const text = studio.openFile(path);
        if (studio.lastError !== "") {
            window.dirty = false;
            return;
        }
        window.filePath = studio.currentFile;
        codeEditor.loadText(text);
        previewTimer.stop();
        window.dirty = false;
        previewNow();
    }

    function openRecent(entry) {
        window.closeMenu();
        let path = entry;
        if (typeof entry === "number")
            path = studio.recentDocuments[entry];
        if (path && path.length > 0)
            window.openPath(path);
    }

    function newFile() {
        const text = studio.newFile();
        window.filePath = "Untitled.qml";
        codeEditor.loadText(text);
        window.dirty = true;
        previewTimer.restart();
    }

    function saveFile() {
        if (window.filePath.length === 0) {
            showSaveAs();
            return;
        }
        saveFileAs(window.filePath);
    }

    function saveFileAs(target) {
        if (target.length === 0)
            return;
        if (studio.saveFile(target, codeEditor.content())) {
            window.filePath = studio.currentFile;
            window.dirty = false;
            previewTimer.restart();
        }
    }

    function showOpen() {
        openDialog.fileName = "";
        openDialog.folder = window.filePath.length > 0 ? studio.parentPath(window.filePath) : studio.rootPath;
        openDialog.open();
    }

    function showSaveAs() {
        saveAsDialog.folder = window.filePath.length > 0 ? studio.parentPath(window.filePath) : studio.rootPath;
        saveAsDialog.fileName = window.filePath.length > 0 ? studio.baseName(window.filePath) : "";
        saveAsDialog.open();
    }

    function previewNow() {
        studio.updatePreview(codeEditor.content(), window.filePath);
    }

    function pollPreview() {
        studio.pollPreview();
        window.refreshSelection();
        window.refreshHover();
        window.refreshHierarchy(false);
    }

    function refreshSelection() {
        const revision = studio.selectionRevision;
        if (revision === window.selectionRevision)
            return;
        window.selectionRevision = revision;
        window.previewWidth = studio.previewWidth;
        window.previewHeight = studio.previewHeight;
        window.selectionBounds = studio.selectionBounds;
        window.selectedType = studio.selectionType;
        window.selectedId = studio.selectionId;
        window.selectedFile = studio.selectionFile;
        window.selectedEditable = studio.selectionEditable;
        window.selectedIndex = studio.selectedIndex;
        window.propertyRows = studio.propertyRows;
    }

    function refreshHover() {
        const revision = studio.hoverRevision;
        if (revision === window.hoverRevision)
            return;
        window.hoverRevision = revision;
        window.hoverBounds = studio.hoverBounds;
        window.hoverType = studio.hoverType;
    }

    function refreshHierarchy(force) {
        if (!force && studio.hierarchyRevision === window.hierarchyRevision)
            return;
        window.hierarchyRevision = studio.hierarchyRevision;
        const rows = studio.hierarchyRows;
        window.hierarchyRows = rows;
        window.hierarchyCount = rows.length;
    }

    function hoverPreview(sceneX, sceneY) {
        if (studio.hoverAt(sceneX, sceneY))
            window.refreshHover();
    }

    function clearPreviewHover() {
        if (studio.clearPreviewHover())
            window.refreshHover();
    }

    function hoverHierarchy(index) {
        if (studio.hoverHierarchy(index))
            window.refreshHover();
    }

    function clearHierarchyHover(index) {
        if (studio.clearHierarchyHover(index))
            window.refreshHover();
    }

    function selectPreview(sceneX, sceneY) {
        studio.clearHover();
        window.refreshHover();
        if (studio.selectAt(sceneX, sceneY))
            window.refreshSelection();
    }

    function selectHierarchy(index) {
        if (studio.selectHierarchy(index))
            window.refreshSelection();
    }

    function toggleHierarchy(index) {
        if (studio.toggleHierarchy(index))
            window.refreshHierarchy(true);
    }

    function applyAnchor(mode) {
        const updated = studio.setSelectedAnchors(codeEditor.content(), mode);
        if (updated.length > 0) {
            codeEditor.loadText(updated);
            previewTimer.stop();
            window.dirty = true;
            window.previewNow();
        }
    }

    function isCustomProperty(name) {
        const rows = window.propertyRows;
        for (var i = 0; i < rows.length; i++) {
            const row = rows[i];
            if (row && row.name === name && row.custom === true)
                return true;
        }
        return false;
    }

    function applyProperty(name, value) {
        if (window.isCustomProperty(name)) {
            if (studio.setSelectedProperty(codeEditor.content(), name, value).length > 0)
                window.previewNow();
            return;
        }
        const updated = studio.setSelectedProperty(codeEditor.content(), name, value);
        if (updated.length > 0) {
            codeEditor.loadText(updated);
            previewTimer.stop();
            window.dirty = true;
            window.previewNow();
        }
    }

    function setPropertyDefault(name, value) {
        const updated = studio.setSelectedDefault(codeEditor.content(), name, value);
        if (updated.length > 0) {
            codeEditor.loadText(updated);
            previewTimer.stop();
            window.dirty = true;
            window.previewNow();
        }
    }

    function insertSnippet(code) {
        if (window.viewMode === "design") {
            if (window.selectedType.length === 0)
                return;
            const updated = studio.insertComponent(codeEditor.content(), code);
            if (updated.length > 0) {
                codeEditor.loadText(updated);
                previewTimer.stop();
                window.dirty = true;
                window.previewNow();
            }
            return;
        }
        codeEditor.insertAtCursor(code);
    }

    function toggleTheme() {
        window.darkMode = !window.darkMode;
    }

    Timer {
        id: previewTimer
        interval: 420
        repeat: false
        onTriggered: window.previewNow()
    }

    Timer {
        id: previewPoll
        interval: 80
        repeat: true
        running: window.previewPending
        onTriggered: window.pollPreview()
    }

    FileDialog {
        id: openDialog
        title: "Open QML File"
        fileMode: FileDialog.OpenFile
        folder: studio.rootPath
        onAccepted: window.openPath(selectedFile)
    }

    FileDialog {
        id: saveAsDialog
        title: "Save As"
        fileMode: FileDialog.SaveFile
        folder: studio.rootPath
        onAccepted: window.saveFileAs(selectedFile)
    }

    // ---------------------------------------------------------------------
    // Menu bar
    // ---------------------------------------------------------------------
    Rectangle {
        id: menuBar
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        height: 30
        color: window.palette.menu

        Rectangle {
            x: 0
            y: parent.height - 1
            width: parent.width
            height: 1
            color: window.palette.border
        }

        Row {
            x: 8
            height: parent.height
            spacing: 2

            ToolButton {
                id: fileMenuButton
                width: 62
                height: 30
                text: "File"
                autoRaise: true
                highlighted: window.openMenu === "file"
                font.pixelSize: 12
                palette: window.palette
                onClicked: window.toggleMenu("file")
            }
            ToolButton {
                id: viewMenuButton
                width: 62
                height: 30
                text: "View"
                autoRaise: true
                highlighted: window.openMenu === "view"
                font.pixelSize: 12
                palette: window.palette
                onClicked: window.toggleMenu("view")
            }
            ToolButton {
                id: windowMenuButton
                width: 84
                height: 30
                text: "Window"
                autoRaise: true
                highlighted: window.openMenu === "window"
                font.pixelSize: 12
                palette: window.palette
                onClicked: window.toggleMenu("window")
            }
            ToolButton {
                id: helpMenuButton
                width: 62
                height: 30
                text: "Help"
                autoRaise: true
                highlighted: window.openMenu === "help"
                font.pixelSize: 12
                palette: window.palette
                onClicked: window.toggleMenu("help")
            }
        }
    }

    // ---------------------------------------------------------------------
    // Keyboard shortcuts for every menu command
    // ---------------------------------------------------------------------
    Shortcut {
        sequence: "Ctrl+N"
        onActivated: window.runMenuAction("new")
    }

    Shortcut {
        sequence: "Ctrl+O"
        onActivated: window.runMenuAction("open")
    }

    Shortcut {
        sequence: "Ctrl+S"
        onActivated: window.runMenuAction("save")
    }

    Shortcut {
        sequence: "Ctrl+Shift+S"
        onActivated: window.runMenuAction("saveAs")
    }

    Shortcut {
        sequence: "Ctrl+Q"
        onActivated: window.runMenuAction("quit")
    }

    Shortcut {
        sequence: "Ctrl+1"
        onActivated: window.runMenuAction("design")
    }

    Shortcut {
        sequence: "Ctrl+2"
        onActivated: window.runMenuAction("code")
    }

    Shortcut {
        sequence: "Ctrl+Shift+F"
        onActivated: window.runMenuAction("fps")
    }

    Shortcut {
        sequence: "Ctrl+Shift+L"
        onActivated: window.runMenuAction("theme")
    }

    Shortcut {
        sequence: "Ctrl+="
        onActivated: window.runMenuAction("zoomIn")
    }

    Shortcut {
        sequence: "Ctrl+-"
        onActivated: window.runMenuAction("zoomOut")
    }

    Shortcut {
        sequence: "Ctrl+Shift+0"
        onActivated: window.runMenuAction("defaultZoom")
    }

    Shortcut {
        sequence: "Ctrl+0"
        onActivated: window.runMenuAction("resetLayout")
    }

    Shortcut {
        sequence: "F1"
        onActivated: window.runMenuAction("about")
    }

    Shortcut {
        sequence: "Escape"
        enabled: window.openMenu.length > 0
        onActivated: window.closeMenu()
    }

    // ---------------------------------------------------------------------
    // Status bar
    // ---------------------------------------------------------------------
    Rectangle {
        id: statusBar
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 24
        color: window.palette.panelAlt

        Rectangle {
            x: 0
            y: 0
            width: parent.width
            height: 1
            color: window.palette.border
        }

        Text {
            x: 14
            y: 0
            width: parent.width * 0.52
            height: 24
            text: (window.dirty ? "● " : "") + studio.status
            color: studio.lastError.length > 0 ? window.palette.red : (window.previewWarningText.length > 0 ? window.palette.yellow : window.palette.faint)
            font.pixelSize: 9
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
        }

        Text {
            x: parent.width * 0.55
            y: 0
            width: 180
            height: 24
            text: window.filePath.length > 0 ? "Ln " + codeEditor.cursorLine + ", Col " + codeEditor.cursorColumn : ""
            color: window.palette.faint
            font.pixelSize: 9
            verticalAlignment: Text.AlignVCenter
        }

        Text {
            anchors.right: parent.right
            anchors.rightMargin: window.showFps ? 96 : 14
            y: 0
            width: 330
            height: 24
            text: (window.previewPending ? "preview rendering" : (window.previewReady ? "preview ready" : "preview unavailable")) + " · " + (window.darkMode ? "dark theme" : "light theme") + " · QtQuick 2.15"
            color: window.palette.faint
            font.pixelSize: 9
            horizontalAlignment: Text.AlignRight
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
        }

        FpsBadge {
            id: fpsBadge
            anchors.right: parent.right
            anchors.rightMargin: 10
            y: 0
            visible: window.showFps
            palette: window.palette
        }
    }

    // ---------------------------------------------------------------------
    // Component hierarchy
    // ---------------------------------------------------------------------
    Panel {
        id: hierarchyPanel
        anchors.left: parent.left
        anchors.leftMargin: 14
        anchors.top: menuBar.bottom
        anchors.topMargin: 12
        width: window.leftPanelWidth
        height: window.hierarchyPanelHeight
        title: "Hierarchy"
        hint: window.hierarchyCount + " component" + (window.hierarchyCount === 1 ? "" : "s")
        palette: window.palette

        TreeView {
            id: hierarchyTree
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.leftMargin: 6
            anchors.rightMargin: 6
            anchors.topMargin: 52
            anchors.bottomMargin: 8
            model: window.hierarchyRows.length
            indentation: 13

            delegate: HierarchyRow {
                width: hierarchyTree.width
                indentation: hierarchyTree.indentation
                row: window.hierarchyRows[index]
                selectedIndex: window.selectedIndex
                palette: window.palette
                onClicked: window.selectHierarchy(objectIndex)
                onToggled: window.toggleHierarchy(objectIndex)
                onHovered: window.hoverHierarchy(objectIndex)
                onHoverExited: window.clearHierarchyHover(objectIndex)
            }
        }

        Text {
            anchors.centerIn: parent
            text: "No components yet"
            visible: window.hierarchyRows.length === 0
            color: window.palette.faint
            font.pixelSize: 10
        }
    }

    // ---------------------------------------------------------------------
    // Component library
    // ---------------------------------------------------------------------
    Panel {
        id: libraryPanel
        anchors.left: parent.left
        anchors.leftMargin: 14
        anchors.top: hierarchyPanel.bottom
        anchors.topMargin: 12
        anchors.bottom: statusBar.top
        anchors.bottomMargin: 12
        width: window.leftPanelWidth
        title: "Components"
        hint: window.viewMode === "design" ? "Click a tile to add it to the selected component" : "Click a tile to insert it at the cursor"
        palette: window.palette

        Item {
            id: libraryScrollHost
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.topMargin: 54
            anchors.bottomMargin: 8
            anchors.leftMargin: 10
            anchors.rightMargin: 10

            MouseArea {
                id: libraryHover
                anchors.fill: parent
                hoverEnabled: true
                acceptedButtons: 0
            }

            Flickable {
                id: libraryFlick
                anchors.fill: parent
                contentHeight: libraryContent.implicitHeight

                Column {
                    id: libraryContent
                    width: parent.width
                    spacing: 2

                    SectionHeader {
                        width: parent.width
                        title: "Basic"
                        count: 4
                        expanded: window.basicExpanded
                        palette: window.palette
                        onToggled: window.basicExpanded = !window.basicExpanded
                    }

                    Rectangle {
                        width: parent.width
                        height: window.basicExpanded ? 166 : 0
                        clip: true
                        color: "#00000000"

                        Behavior on height {
                            NumberAnimation {
                                duration: 150
                                easing: Easing.OutCubic
                            }
                        }

                        Column {
                            width: parent.width
                            spacing: 6

                            Row {
                                width: parent.width
                                spacing: 6

                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "Rectangle"
                                    kind: "rectangle"
                                    hint: "Filled shape"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("Rectangle {\n    width: 160\n    height: 90\n    radius: 12\n    color: \"#4c8dd8\"\n}\n")
                                }
                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "Text"
                                    kind: "text"
                                    hint: "Labels & copy"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("Text {\n    text: \"Hello QML\"\n    color: \"white\"\n    font.pixelSize: 24\n}\n")
                                }
                            }

                            Row {
                                width: parent.width
                                spacing: 6

                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "Image"
                                    kind: "image"
                                    hint: "Bitmap asset"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("Image {\n    width: 120\n    height: 120\n    source: \"image.png\"\n    fillMode: Image.PreserveAspectFit\n}\n")
                                }
                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "Row"
                                    kind: "row"
                                    hint: "Horizontal layout"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("Row {\n    spacing: 8\n    Rectangle { width: 40; height: 40; radius: 8; color: \"#4c8dd8\" }\n    Rectangle { width: 40; height: 40; radius: 8; color: \"#57d39b\" }\n}\n")
                                }
                            }
                        }
                    }

                    SectionHeader {
                        width: parent.width
                        title: "Interaction"
                        count: 4
                        expanded: window.interactionExpanded
                        palette: window.palette
                        onToggled: window.interactionExpanded = !window.interactionExpanded
                    }

                    Rectangle {
                        width: parent.width
                        height: window.interactionExpanded ? 166 : 0
                        clip: true
                        color: "#00000000"

                        Behavior on height {
                            NumberAnimation {
                                duration: 150
                                easing: Easing.OutCubic
                            }
                        }

                        Column {
                            width: parent.width
                            spacing: 6

                            Row {
                                width: parent.width
                                spacing: 6

                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "MouseArea"
                                    kind: "mouseArea"
                                    hint: "Pointer input"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("MouseArea {\n    anchors.fill: parent\n    onClicked: console.log(\"clicked\")\n}\n")
                                }
                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "TextInput"
                                    kind: "text"
                                    hint: "Single line edit"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("TextInput {\n    width: 220\n    height: 34\n    placeholderText: \"Type here\"\n}\n")
                                }
                            }

                            Row {
                                width: parent.width
                                spacing: 6

                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "ListView"
                                    kind: "row"
                                    hint: "Scrollable rows"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("ListView {\n    width: 240\n    height: 200\n    model: 5\n    delegate: Rectangle {\n        width: parent.width\n        height: 34\n        color: \"#202a36\"\n        Text { anchors.centerIn: parent; text: \"Row \" + index }\n    }\n}\n")
                                }
                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "Timer"
                                    kind: "timer"
                                    hint: "Delayed action"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("Timer {\n    interval: 1000\n    running: true\n    onTriggered: console.log(\"tick\")\n}\n")
                                }
                            }
                        }
                    }

                    SectionHeader {
                        width: parent.width
                        title: "Motion & Style"
                        count: 4
                        expanded: window.motionExpanded
                        palette: window.palette
                        onToggled: window.motionExpanded = !window.motionExpanded
                    }

                    Rectangle {
                        width: parent.width
                        height: window.motionExpanded ? 166 : 0
                        clip: true
                        color: "#00000000"

                        Behavior on height {
                            NumberAnimation {
                                duration: 150
                                easing: Easing.OutCubic
                            }
                        }

                        Column {
                            width: parent.width
                            spacing: 6

                            Row {
                                width: parent.width
                                spacing: 6

                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "Behavior"
                                    kind: "behavior"
                                    hint: "Animated property"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("Behavior on x {\n    NumberAnimation { duration: 250; easing: Easing.OutCubic }\n}\n")
                                }
                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "Animation"
                                    kind: "animation"
                                    hint: "Keyframe motion"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("NumberAnimation {\n    target: parent\n    property: \"opacity\"\n    from: 0\n    to: 1\n    duration: 300\n    running: true\n}\n")
                                }
                            }

                            Row {
                                width: parent.width
                                spacing: 6

                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "Gradient"
                                    kind: "gradient"
                                    hint: "Color blend"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("Rectangle {\n    width: 200\n    height: 120\n    gradient: Gradient {\n        GradientStop { position: 0.0; color: \"#4c8dd8\" }\n        GradientStop { position: 1.0; color: \"#c79bff\" }\n    }\n}\n")
                                }
                                DesignElement {
                                    width: (parent.width - 6) / 2
                                    name: "State"
                                    kind: "state"
                                    hint: "Declarative mode"
                                    palette: window.palette
                                    onClicked: window.insertSnippet("states: [\n    State {\n        name: \"active\"\n        PropertyChanges { target: root; opacity: 0.5 }\n    }\n]\n")
                                }
                            }
                        }
                    }
                }
            }
        }

        ScrollBar {
            id: libraryScrollIndicator
            anchors.top: libraryFlick.top
            anchors.bottom: libraryFlick.bottom
            anchors.right: libraryFlick.right
            anchors.rightMargin: 4
            width: 6
            orientation: Qt.Vertical
            policy: ScrollBar.AsNeeded
            interactive: false
            active: libraryHover.containsMouse
            size: libraryFlick.height / Math.max(1, libraryFlick.contentHeight)
            position: libraryFlick.contentY / Math.max(1, libraryFlick.contentHeight)
            palette: window.palette
        }
    }

    // ---------------------------------------------------------------------
    // Design surface and code editor
    // ---------------------------------------------------------------------
    Panel {
        id: designPanel
        anchors.left: hierarchyPanel.right
        anchors.right: propertiesPanel.left
        anchors.top: menuBar.bottom
        anchors.bottom: statusBar.top
        anchors.leftMargin: 12
        anchors.rightMargin: 12
        anchors.topMargin: 12
        anchors.bottomMargin: 12
        title: "Design"
        hint: window.viewMode === "design" ? (window.selectedType.length > 0 ? "Selected " + window.selectedType + (window.selectedId.length > 0 ? " · " + window.selectedId : "") : "Click a component to select it") : ((window.dirty ? "● " : "") + window.filePath)
        tabs: ["Design", "Code"]
        activeTab: window.viewMode === "design" ? 0 : 1
        palette: window.palette
        onTabClicked: window.viewMode = index === 0 ? "design" : "code"

        PreviewSurface {
            id: previewSurface
            visible: window.viewMode === "design"
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.leftMargin: 10
            anchors.rightMargin: 10
            anchors.topMargin: 54
            anchors.bottomMargin: 10
            source: window.previewSource
            errorText: window.previewErrorText
            emptyText: window.filePath.length === 0 ? "Open a QML file to start designing" : (window.previewPending ? "Rendering preview…" : "Preview will appear here")
            previewWidth: window.previewWidth
            previewHeight: window.previewHeight
            zoom: window.previewZoom
            selectionBounds: window.selectionBounds
            hoverBounds: window.hoverBounds
            selectionLabel: window.selectedType
            palette: window.palette
            onSelected: window.selectPreview(sceneX, sceneY)
            onHovered: window.hoverPreview(sceneX, sceneY)
            onHoverCleared: window.clearPreviewHover()
        }

        CodeEditor {
            id: codeEditor
            visible: window.viewMode === "code"
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.leftMargin: 10
            anchors.rightMargin: 10
            anchors.topMargin: 54
            anchors.bottomMargin: 10
            palette: window.palette
            onEdited: {
                window.dirty = true;
                previewTimer.restart();
            }
        }
    }

    // ---------------------------------------------------------------------
    // Property editor
    // ---------------------------------------------------------------------
    Panel {
        id: propertiesPanel
        anchors.right: parent.right
        anchors.rightMargin: 14
        anchors.top: menuBar.bottom
        anchors.topMargin: 12
        anchors.bottom: statusBar.top
        anchors.bottomMargin: 12
        width: Math.max(240, Math.min(560, window.rightPanelWidth))
        title: "Properties"
        hint: window.selectedType.length > 0 ? window.selectedType + (window.selectedId.length > 0 ? " · " + window.selectedId : "") : (window.previewReady ? "Nothing selected" : "Preview unavailable")
        palette: window.palette

        Item {
            id: propertiesScrollHost
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.leftMargin: 10
            anchors.rightMargin: 10
            anchors.topMargin: 54
            anchors.bottomMargin: 8

            MouseArea {
                id: propertiesHover
                anchors.fill: parent
                hoverEnabled: true
                acceptedButtons: 0
            }

            Flickable {
                id: propertiesFlick
                anchors.fill: parent
                contentHeight: propertiesContent.implicitHeight

                Column {
                    id: propertiesContent
                    width: parent.width
                    spacing: 4

                    Text {
                        width: parent.width
                        height: 30
                        text: window.selectedType.length > 0 ? window.selectedType + (window.selectedId.length > 0 ? "  #" + window.selectedId : "") : "No component selected"
                        color: window.palette.text
                        font.pixelSize: 12
                        font.bold: true
                        verticalAlignment: Text.AlignVCenter
                        elide: Text.ElideRight
                    }

                    Text {
                        width: parent.width
                        height: window.selectedType.length > 0 && !window.selectedEditable ? 28 : 0
                        text: window.selectedFile.length > 0 ? "Defined in " + window.selectedFile : ""
                        visible: window.selectedType.length > 0 && !window.selectedEditable
                        color: window.palette.yellow
                        font.pixelSize: 9
                        wrapMode: Text.WordWrap
                        elide: Text.ElideRight
                    }

                    Rectangle {
                        width: parent.width
                        height: 1
                        color: window.palette.border
                    }

                    Text {
                        width: parent.width
                        height: window.customPropertyRows.length > 0 ? 18 : 0
                        visible: window.customPropertyRows.length > 0
                        text: "CUSTOM PROPERTIES"
                        color: window.palette.muted
                        font.pixelSize: 8
                        font.bold: true
                        font.letterSpacing: 1.1
                        verticalAlignment: Text.AlignBottom
                    }

                    Repeater {
                        model: window.customPropertyRows.length

                        delegate: PropertyField {
                            width: propertiesContent.width
                            row: window.customPropertyRows[index]
                            palette: window.palette
                            onEdited: window.applyProperty(window.customPropertyRows[index].name, value)
                            onDefaultRequested: window.setPropertyDefault(window.customPropertyRows[index].name, value)
                        }
                    }

                    Text {
                        width: parent.width
                        height: window.inheritedPropertyRows.length > 0 ? 18 : 0
                        visible: window.inheritedPropertyRows.length > 0
                        text: "INHERITED PROPERTIES"
                        color: window.palette.muted
                        font.pixelSize: 8
                        font.bold: true
                        font.letterSpacing: 1.1
                        verticalAlignment: Text.AlignBottom
                    }

                    AnchorPresets {
                        id: anchorPresets
                        width: parent.width
                        height: 42
                        visible: window.selectedType.length > 0 && window.selectedEditable && window.selectedType !== "Window" && window.selectedType !== "ApplicationWindow"
                        palette: window.palette
                        onPresetSelected: window.applyAnchor(mode)
                    }

                    Repeater {
                        model: window.inheritedPropertyRows.length

                        delegate: PropertyField {
                            width: propertiesContent.width
                            row: window.inheritedPropertyRows[index]
                            palette: window.palette
                            onEdited: window.applyProperty(window.inheritedPropertyRows[index].name, value)
                        }
                    }

                    Text {
                        width: parent.width
                        height: 40
                        visible: window.propertyRows.length === 0
                        text: window.previewReady ? (window.selectedType.length > 0 ? "This component has no editable properties." : "Click a component in the design view or hierarchy to edit its properties.") : "Live property editing needs a native preview."
                        color: window.palette.faint
                        font.pixelSize: 10
                        wrapMode: Text.WordWrap
                        verticalAlignment: Text.AlignTop
                    }
                }
            }
        }

        ScrollBar {
            id: propertiesScrollIndicator
            anchors.top: propertiesFlick.top
            anchors.bottom: propertiesFlick.bottom
            anchors.right: propertiesFlick.right
            anchors.rightMargin: 4
            width: 6
            orientation: Qt.Vertical
            policy: ScrollBar.AsNeeded
            interactive: false
            active: propertiesHover.containsMouse
            size: propertiesFlick.height / Math.max(1, propertiesFlick.contentHeight)
            position: propertiesFlick.contentY / Math.max(1, propertiesFlick.contentHeight)
            palette: window.palette
        }
    }

    // ---------------------------------------------------------------------
    // Panel separators
    // ---------------------------------------------------------------------
    MouseArea {
        id: leftDivider
        x: 14 + window.leftPanelWidth + 2
        anchors.top: menuBar.bottom
        anchors.topMargin: 12
        anchors.bottom: statusBar.top
        anchors.bottomMargin: 12
        width: 8
        hoverEnabled: true
        cursorShape: 6
        onPressed: window.beginResize("left", mouseX, mouseY)
        onReleased: window.endResize()
        onPositionChanged: {
            if (window.resizing)
                window.resizeBy(mouseX, mouseY);
        }

        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            width: 2
            height: parent.height
            radius: 1
            color: parent.containsMouse || window.resizeMode === "left" ? window.palette.accent : window.palette.border
            opacity: parent.containsMouse || window.resizeMode === "left" ? 1 : 0.55
        }
    }

    MouseArea {
        id: rightDivider
        x: window.width - 14 - window.rightPanelWidth - 10
        anchors.top: menuBar.bottom
        anchors.topMargin: 12
        anchors.bottom: statusBar.top
        anchors.bottomMargin: 12
        width: 8
        hoverEnabled: true
        cursorShape: 6
        onPressed: window.beginResize("right", mouseX, mouseY)
        onReleased: window.endResize()
        onPositionChanged: {
            if (window.resizing)
                window.resizeBy(mouseX, mouseY);
        }

        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            width: 2
            height: parent.height
            radius: 1
            color: parent.containsMouse || window.resizeMode === "right" ? window.palette.accent : window.palette.border
            opacity: parent.containsMouse || window.resizeMode === "right" ? 1 : 0.55
        }
    }

    MouseArea {
        id: hierarchyDivider
        x: 14
        anchors.top: hierarchyPanel.bottom
        anchors.topMargin: 2
        width: window.leftPanelWidth
        height: 8
        hoverEnabled: true
        cursorShape: 5
        onPressed: window.beginResize("hierarchy", mouseX, mouseY)
        onReleased: window.endResize()
        onPositionChanged: {
            if (window.resizing)
                window.resizeBy(mouseX, mouseY);
        }

        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            height: 2
            radius: 1
            color: parent.containsMouse || window.resizeMode === "hierarchy" ? window.palette.accent : window.palette.border
            opacity: parent.containsMouse || window.resizeMode === "hierarchy" ? 1 : 0.55
        }
    }

    // ---------------------------------------------------------------------
    // Menus
    // ---------------------------------------------------------------------
    MouseArea {
        id: menuDismiss
        x: 0
        y: menuBar.height
        width: parent.width
        height: parent.height - menuBar.height
        visible: window.openMenu !== ""
        onClicked: window.closeMenu()
    }

    Menu {
        id: fileMenu
        visible: window.openMenu === "file"
        anchors.top: menuBar.bottom
        anchors.left: fileMenuButton.left
        width: 360
        palette: window.palette

        MenuItem {
            id: newMenuItem
            text: "New"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("new")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+N"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        MenuItem {
            id: openMenuItem
            text: "Open…"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("open")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+O"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        Repeater {
            model: window.recentDocuments.length > 0 ? 1 : 0

            delegate: MenuSeparator {
                palette: window.palette
            }
        }
        Repeater {
            model: window.recentDocuments.length > 0 ? 1 : 0

            delegate: MenuItem {
                id: recentHeaderMenuItem
                text: "Recent Documents"
                enabled: false
                font.pixelSize: 10
                font.bold: true
                palette: window.palette
            }
        }
        Repeater {
            model: window.recentDocuments

            delegate: MenuItem {
                id: recentMenuItem
                text: modelData
                font.pixelSize: 11
                palette: window.palette
                onTriggered: window.openRecent(modelData)
            }
        }
        MenuSeparator {
            palette: window.palette
        }
        MenuItem {
            id: saveMenuItem
            text: "Save"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("save")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+S"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        MenuItem {
            id: saveAsMenuItem
            text: "Save As…"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("saveAs")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+Shift+S"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        MenuSeparator {
            palette: window.palette
        }
        MenuItem {
            id: quitMenuItem
            text: "Quit"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("quit")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+Q"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
    }

    Menu {
        id: viewMenu
        visible: window.openMenu === "view"
        anchors.top: menuBar.bottom
        anchors.left: viewMenuButton.left
        width: 224
        palette: window.palette
        onVisibleChanged: {
            if (visible)
                window.syncMenuChecks();
        }

        MenuItem {
            id: designMenuItem
            text: "Design Mode"
            checkable: true
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("design")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+1"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        MenuItem {
            id: codeMenuItem
            text: "Code Mode"
            checkable: true
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("code")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+2"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        MenuSeparator {
            palette: window.palette
        }
        MenuItem {
            id: zoomInMenuItem
            text: "Zoom In"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("zoomIn")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+="
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        MenuItem {
            id: zoomOutMenuItem
            text: "Zoom Out"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("zoomOut")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+-"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        MenuItem {
            id: defaultZoomMenuItem
            text: "Default Zoom"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("defaultZoom")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+Shift+0"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        MenuSeparator {
            palette: window.palette
        }
        MenuItem {
            id: fpsMenuItem
            text: "Show FPS Counter"
            checkable: true
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("fps")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+Shift+F"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
        MenuItem {
            id: themeMenuItem
            text: "Light Theme"
            checkable: true
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("theme")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+Shift+L"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
    }

    Menu {
        id: windowMenu
        visible: window.openMenu === "window"
        anchors.top: menuBar.bottom
        anchors.left: windowMenuButton.left
        width: 224
        palette: window.palette

        MenuItem {
            id: resetLayoutMenuItem
            text: "Reset Panel Layout"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("resetLayout")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "Ctrl+0"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
    }

    Menu {
        id: helpMenu
        visible: window.openMenu === "help"
        anchors.top: menuBar.bottom
        anchors.left: helpMenuButton.left
        width: 224
        palette: window.palette

        MenuItem {
            id: aboutMenuItem
            text: "About qmlrs Studio"
            font.pixelSize: 12
            palette: window.palette
            onTriggered: window.runMenuAction("about")
            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                y: 0
                height: 28
                text: "F1"
                color: window.palette.faint
                font.pixelSize: 10
                verticalAlignment: Text.AlignVCenter
            }
        }
    }

    // ---------------------------------------------------------------------
    // About dialog
    // ---------------------------------------------------------------------
    Dialog {
        id: aboutDialog
        width: 460
        height: 252
        title: "About qmlrs Studio"
        visible: window.aboutOpen
        modal: true
        font.pixelSize: 12
        palette: window.palette

        Rectangle {
            x: 24
            y: 62
            width: 44
            height: 44
            radius: 10
            color: window.palette.accent

            Text {
                anchors.centerIn: parent
                text: "Q"
                color: window.palette.accentText
                font.pixelSize: 22
                font.bold: true
            }
        }

        Text {
            x: 84
            y: 62
            width: parent.width - 108
            height: 24
            text: "qmlrs Studio"
            color: window.palette.text
            font.pixelSize: 18
            font.bold: true
            verticalAlignment: Text.AlignVCenter
        }

        Text {
            x: 84
            y: 88
            width: parent.width - 108
            height: 18
            text: "QML design & live preview"
            color: window.palette.muted
            font.pixelSize: 11
        }

        Rectangle {
            x: 24
            y: 122
            width: parent.width - 48
            height: 1
            color: window.palette.border
        }

        Text {
            x: 24
            y: 134
            width: parent.width - 48
            height: 56
            text: "A design tool built on the qmlrs runtime. Edit QML, select components in the live preview, and tune properties without leaving the canvas."
            color: window.palette.muted
            font.pixelSize: 11
            wrapMode: Text.WordWrap
        }

        Text {
            x: 24
            y: 202
            width: parent.width - 140
            height: 18
            text: "QtQuick 2.15 · pure Rust runtime"
            color: window.palette.faint
            font.pixelSize: 10
        }

        ToolButton {
            id: aboutClose
            anchors.right: parent.right
            anchors.rightMargin: 20
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 16
            text: "Close"
            highlighted: true
            autoRaise: false
            font.pixelSize: 12
            palette: window.palette
            onClicked: window.aboutOpen = false
        }
    }
}
