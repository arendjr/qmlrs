import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 960
    height: 640
    visible: true
    title: "qmlrs — Gradients"
    color: "#080d1a"

    FpsCounter {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 22
    }

    Text {
        x: 48
        y: 34
        text: "Gradients"
        color: "#f4f7ff"
        font.pixelSize: 30
        font.bold: true
    }
    Text {
        x: 48
        y: 74
        text: "Vertical and horizontal multi-stop gradients, animated on the GPU"
        color: "#6879a3"
        font.pixelSize: 14
    }

    Rectangle {
        x: 90
        y: 150
        width: 220
        height: 280
        radius: 24
        border.width: 1
        border.color: "#39496e"
        gradient: Gradient {
            orientation: Gradient.Vertical
            GradientStop {
                position: 0.0
                color: "#ff6b7a"
            }
            GradientStop {
                position: 0.48
                color: "#ffcf70"
            }
            GradientStop {
                position: 1.0
                color: "#3ddc97"
            }
        }
    }
    Text {
        x: 90
        y: 442
        text: "Vertical · 3 stops"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Rectangle {
        x: 370
        y: 150
        width: 220
        height: 280
        radius: 24
        border.width: 1
        border.color: "#39496e"
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop {
                position: 0.0
                color: "#79a8ff"
            }
            GradientStop {
                position: 0.55
                color: "#d58cff"
            }
            GradientStop {
                position: 1.0
                color: "#ff6b7a"
            }
        }
    }
    Text {
        x: 370
        y: 442
        text: "Horizontal · 3 stops"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Rectangle {
        x: 650
        y: 150
        width: 220
        height: 280
        radius: 24
        border.width: 1
        border.color: "#39496e"
        gradient: Gradient {
            orientation: Gradient.Vertical
            GradientStop {
                id: pulseA
                position: 0.0
                color: "#0b1020"
            }
            GradientStop {
                id: pulseB
                position: 0.55
                color: "#3ddc97"
            }
            GradientStop {
                id: pulseC
                position: 1.0
                color: "#79a8ff"
            }
        }
    }
    Text {
        x: 650
        y: 442
        text: "ColorAnimation on GradientStop"
        color: "#8090b8"
        font.pixelSize: 13
    }

    SequentialAnimation {
        running: true
        loops: Animation.Infinite
        ColorAnimation {
            target: pulseB
            property: "color"
            from: "#3ddc97"
            to: "#ffcf70"
            duration: 1200
        }
        ColorAnimation {
            target: pulseB
            property: "color"
            from: "#ffcf70"
            to: "#d58cff"
            duration: 1200
        }
        ColorAnimation {
            target: pulseB
            property: "color"
            from: "#d58cff"
            to: "#3ddc97"
            duration: 1200
        }
    }
    SequentialAnimation {
        running: true
        loops: Animation.Infinite
        ColorAnimation {
            target: pulseC
            property: "color"
            from: "#79a8ff"
            to: "#ff6b7a"
            duration: 1600
        }
        ColorAnimation {
            target: pulseC
            property: "color"
            from: "#ff6b7a"
            to: "#79a8ff"
            duration: 1600
        }
    }

    Rectangle {
        x: 90
        y: 486
        width: 780
        height: 86
        radius: 20
        border.width: 1
        border.color: "#2a3758"
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop {
                position: 0.0
                color: "#101a32"
            }
            GradientStop {
                position: 0.25
                color: "#1b3157"
            }
            GradientStop {
                position: 0.5
                color: "#263f72"
            }
            GradientStop {
                position: 0.75
                color: "#1b3157"
            }
            GradientStop {
                position: 1.0
                color: "#101a32"
            }
        }

        Text {
            anchors.centerIn: parent
            text: "Five-stop horizontal ramp inside a rounded, bordered rectangle"
            color: "#9fb3e6"
            font.pixelSize: 14
        }
    }
}
