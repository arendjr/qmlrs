import QtQuick 2.15
import QtQuick.Window 2.15
import QtWebView 1.15

Window {
    id: window
    width: 1080
    height: 720
    visible: true
    title: "qmlrs — WebView"
    color: "#080d1a"

    property string pageTitle: "Inline demo"
    property string status: "Waiting for content"
    property string scriptResult: "Not run yet"
    property string demoHtml: "<!doctype html><html><head><title>qmlrs WebView</title><style>body{margin:0;background:#0f172a;color:#e2e8f0;font-family:sans-serif}main{padding:32px}h1{margin:0 0 12px;color:#79a8ff}code{background:#1e293b;padding:2px 6px;border-radius:4px}p{line-height:1.6}button{margin-top:18px;padding:10px 18px;border:0;border-radius:8px;background:#3ddc97;color:#06231a;font-weight:600}#out{margin-top:18px;font-size:15px}</style></head><body><main><h1>Hello from the WebView</h1><p>This document is rendered by <strong>Servo</strong> on native builds and by an <code>&lt;iframe&gt;</code> on web builds.</p><p>The toolbar around it is regular QML.</p><button onclick='document.getElementById(\"out\").textContent=\"HTML button clicked\";document.title=\"HTML updated\"'>Click the HTML button</button><p id='out'>Waiting for interaction…</p></main></body></html>"

    function navigate(target) {
        var url = target.trim();
        if (url.length === 0) {
            return;
        }
        if (url.indexOf("://") < 0) {
            url = "https://" + url;
        }
        web.url = url;
    }

    FpsCounter {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 22
    }

    Text {
        x: 40
        y: 28
        text: "WebView"
        color: "#f4f7ff"
        font.pixelSize: 30
        font.bold: true
    }
    Text {
        x: 40
        y: 68
        text: "Servo on native builds · iframe in the browser"
        color: "#6879a3"
        font.pixelSize: 14
    }

    Rectangle {
        x: 40
        y: 108
        width: 1000
        height: 52
        radius: 14
        color: "#101831"
        border.width: 1
        border.color: "#26335c"

        Rectangle {
            id: backButton
            x: 10
            y: 8
            width: 76
            height: 36
            radius: 9
            color: backArea.pressed ? "#1f3159" : "#16213d"
            border.width: 1
            border.color: "#2a3c69"
            opacity: web.canGoBack ? 1.0 : 0.45

            Text {
                anchors.centerIn: parent
                text: "Back"
                color: "#d8e1ff"
                font.pixelSize: 13
            }
            MouseArea {
                id: backArea
                anchors.fill: parent
                onClicked: web.goBack()
            }
        }

        Rectangle {
            x: 94
            y: 8
            width: 76
            height: 36
            radius: 9
            color: forwardArea.pressed ? "#1f3159" : "#16213d"
            border.width: 1
            border.color: "#2a3c69"
            opacity: web.canGoForward ? 1.0 : 0.45

            Text {
                anchors.centerIn: parent
                text: "Forward"
                color: "#d8e1ff"
                font.pixelSize: 13
            }
            MouseArea {
                id: forwardArea
                anchors.fill: parent
                onClicked: web.goForward()
            }
        }

        Rectangle {
            x: 178
            y: 8
            width: 76
            height: 36
            radius: 9
            color: reloadArea.pressed ? "#1f3159" : "#16213d"
            border.width: 1
            border.color: "#2a3c69"

            Text {
                anchors.centerIn: parent
                text: "Reload"
                color: "#d8e1ff"
                font.pixelSize: 13
            }
            MouseArea {
                id: reloadArea
                anchors.fill: parent
                onClicked: web.reload()
            }
        }

        Rectangle {
            x: 262
            y: 8
            width: 76
            height: 36
            radius: 9
            color: stopArea.pressed ? "#1f3159" : "#16213d"
            border.width: 1
            border.color: "#2a3c69"

            Text {
                anchors.centerIn: parent
                text: "Stop"
                color: "#d8e1ff"
                font.pixelSize: 13
            }
            MouseArea {
                id: stopArea
                anchors.fill: parent
                onClicked: web.stop()
            }
        }

        TextInput {
            id: urlInput
            x: 352
            y: 14
            width: 476
            height: 24
            color: "#f4f7ff"
            selectionColor: "#79a8ff"
            selectedTextColor: "#081020"
            font.pixelSize: 14
            clip: true
            onAccepted: window.navigate(text)

            Text {
                anchors.fill: parent
                visible: urlInput.text.length === 0
                text: "Enter a URL and press Enter"
                color: "#5c6c96"
                font.pixelSize: 14
            }
        }

        Rectangle {
            x: 836
            y: 8
            width: 70
            height: 36
            radius: 9
            color: goArea.pressed ? "#2fb984" : "#3ddc97"

            Text {
                anchors.centerIn: parent
                text: "Go"
                color: "#06231a"
                font.pixelSize: 13
                font.bold: true
            }
            MouseArea {
                id: goArea
                anchors.fill: parent
                onClicked: window.navigate(urlInput.text)
            }
        }

        Rectangle {
            x: 914
            y: 8
            width: 76
            height: 36
            radius: 9
            color: demoArea.pressed ? "#1f3159" : "#16213d"
            border.width: 1
            border.color: "#2a3c69"

            Text {
                anchors.centerIn: parent
                text: "Demo"
                color: "#d8e1ff"
                font.pixelSize: 13
            }
            MouseArea {
                id: demoArea
                anchors.fill: parent
                onClicked: web.loadHtml(window.demoHtml)
            }
        }
    }

    Rectangle {
        x: 40
        y: 178
        width: 1000
        height: 494
        radius: 16
        color: "#0c1428"
        border.width: 1
        border.color: "#26335c"
        clip: true

        WebView {
            id: web
            anchors.fill: parent
            anchors.margins: 1
            backgroundColor: "#ffffff"

            onLoadingChanged: {
                if (loadRequest.status === WebView.LoadStartedStatus) {
                    window.status = "Loading…";
                } else if (loadRequest.status === WebView.LoadSucceededStatus) {
                    window.status = "Loaded";
                } else if (loadRequest.status === WebView.LoadFailedStatus) {
                    window.status = "Failed: " + loadRequest.errorString;
                } else if (loadRequest.status === WebView.LoadStoppedStatus) {
                    window.status = "Stopped";
                }
            }
            onTitleChanged: {
                window.pageTitle = title;
            }
        }

        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            height: 3
            visible: web.loading
            color: "#26335c"

            Rectangle {
                width: parent.width * web.loadProgress / 100
                height: parent.height
                color: "#3ddc97"
            }
        }
    }

    Rectangle {
        x: 40
        y: 684
        width: 1000
        height: 28

        Text {
            x: 0
            text: window.status
            color: "#7f8fba"
            font.pixelSize: 12
        }
        Text {
            x: 170
            text: "Title: " + window.pageTitle
            color: "#7f8fba"
            font.pixelSize: 12
        }
        Text {
            x: 560
            text: "runJavaScript: " + window.scriptResult
            color: "#7f8fba"
            font.pixelSize: 12
        }

        Rectangle {
            x: 880
            y: -2
            width: 120
            height: 24
            radius: 7
            color: jsArea.pressed ? "#1f3159" : "#16213d"
            border.width: 1
            border.color: "#2a3c69"

            Text {
                anchors.centerIn: parent
                text: "Run JS"
                color: "#d8e1ff"
                font.pixelSize: 12
            }
            MouseArea {
                id: jsArea
                anchors.fill: parent
                onClicked: {
                    web.runJavaScript("document.getElementById('out') && (document.getElementById('out').textContent = 'Updated via runJavaScript', document.title = 'Scripted'); document.title", function (result) {
                        window.scriptResult = result;
                    });
                }
            }
        }
    }

    Component.onCompleted: {
        web.loadHtml(window.demoHtml);
    }
}
