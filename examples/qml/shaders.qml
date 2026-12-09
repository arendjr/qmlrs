import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    id: window
    width: 960
    height: 640
    visible: true
    title: "qmlrs — ShaderEffect"
    color: "#080d1a"

    FpsCounter {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 22
    }

    Text {
        x: 48
        y: 34
        text: "WGSL shader effects"
        color: "#f4f7ff"
        font.pixelSize: 30
        font.bold: true
    }
    Text {
        x: 48
        y: 74
        text: "Custom fragment programs running in the same wgpu render pass"
        color: "#6879a3"
        font.pixelSize: 14
    }

    Rectangle {
        x: 78
        y: 142
        width: 390
        height: 340
        radius: 26
        color: "#111a31"
        border.width: 1
        border.color: "#2b3b61"
    }
    ShaderEffect {
        x: 92
        y: 156
        width: 362
        height: 312
        fragmentShader: `
            @fragment
            fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
                let p = (in.uv - vec2<f32>(0.5)) * 2.0;
                let t = u.time;
                let wave = sin(p.x * 5.0 + t * 1.7) + cos(p.y * 4.0 - t * 1.3);
                let d = length(p) + wave * 0.12;
                let r = 0.5 + 0.5 * sin(d * 7.0 + t * 2.0);
                let g = 0.5 + 0.5 * sin(d * 6.0 + t * 1.6 + 2.094);
                let b = 0.5 + 0.5 * sin(d * 5.0 + t * 1.2 + 4.188);
                return vec4<f32>(r, g, b, 1.0);
            }
        `
    }
    Text {
        x: 78
        y: 500
        text: "Animated plasma · u.time"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Rectangle {
        x: 500
        y: 142
        width: 382
        height: 340
        radius: 26
        color: "#111a31"
        border.width: 1
        border.color: "#2b3b61"
    }
    ShaderEffect {
        x: 514
        y: 156
        width: 354
        height: 312
        color: "#ffcf70"
        fragmentShader: `
            @fragment
            fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
                let p = (in.uv - vec2<f32>(0.5)) * 2.0;
                let radius = length(p);
                let angle = atan2(p.y, p.x);
                let rings = 0.5 + 0.5 * sin(radius * 24.0 - u.time * 3.0 + angle * 2.0);
                let vignette = smoothstep(1.0, 0.2, radius);
                let tint = mix(in.color.rgb, vec3<f32>(0.28, 0.55, 1.0), rings);
                return vec4<f32>(tint * vignette, 1.0);
            }
        `
    }
    Text {
        x: 500
        y: 500
        text: "Rings + vertex color · u.resolution"
        color: "#8090b8"
        font.pixelSize: 13
    }

    Text {
        x: 78
        y: 548
        width: 804
        height: 50
        text: "ShaderEffect accepts a WGSL fragment entry point named fs_main. The runtime supplies VsOut (uv, color), u.time and u.resolution, caches pipelines by shader source, and redraws continuously while live is true."
        color: "#60719b"
        font.pixelSize: 13
        wrapMode: Text.WordWrap
    }
}
