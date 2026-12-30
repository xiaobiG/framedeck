import QtQuick
import QtQuick.Layouts

// A small, resolution-independent illustration. No network, media decoding
// or looping animation while the editor is idle.
Item {
    id: welcome
    required property bool dragging
    signal addFiles()
    signal playDemo()
    signal openDirectory()
    readonly property bool compact: height < 520

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop { position: 0; color: "#1b1d27" }
            GradientStop { position: 0.64; color: "#13141a" }
            GradientStop { position: 1; color: "#101116" }
        }
    }
    Rectangle {
        anchors.fill: parent; anchors.margins: 14
        radius: 16; border.width: 2; border.color: "#ff9377"; color: "#16ff8069"
        opacity: welcome.dragging ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 130 } }
    }
    Column {
        anchors.centerIn: parent; anchors.verticalCenterOffset: -8
        spacing: welcome.compact ? 12 : 17
        Item {
            anchors.horizontalCenter: parent.horizontalCenter
            width: 530; height: welcome.compact ? 168 : 232
            scale: (welcome.compact ? 0.8 : 1) * (welcome.dragging ? 1.075 : 1)
            Behavior on scale { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
            Repeater {
                model: 3
                Canvas {
                    id: frame
                    required property int index
                    readonly property int side: index - 1
                    anchors.centerIn: parent
                    anchors.horizontalCenterOffset: side * (welcome.dragging ? 138 : 120)
                    anchors.verticalCenterOffset: side === 0 ? -8 : 7
                    rotation: side * (welcome.dragging ? 13 : 9)
                    z: side === 0 ? 1 : 0
                    width: 306; height: 208
                    Behavior on anchors.horizontalCenterOffset { NumberAnimation { duration: 175 } }
                    Behavior on rotation { NumberAnimation { duration: 175 } }
                    onPaint: {
                        const c = getContext("2d")
                        c.reset()
                        c.translate(25, 23)
                        const colors = [
                            ["#123762", "#55bdcf", "#ffe7b3", "#408295", "#244c71", "#122643"],
                            ["#563b77", "#f57771", "#ffca86", "#e16a59", "#953f55", "#351f42"],
                            ["#162259", "#6354be", "#e89acc", "#7965c6", "#403780", "#1e1d49"]
                        ][index]
                        function gradient(y, end, top, mid, last) {
                            const g = c.createLinearGradient(0, y, 0, end)
                            g.addColorStop(0, top); g.addColorStop(.62, mid); g.addColorStop(1, last)
                            return g
                        }
                        c.beginPath()
                        c.roundedRect(0, 0, 256, 154, 13, 13)
                        c.shadowColor = "#9c050613"; c.shadowBlur = 18; c.shadowOffsetY = 9
                        c.fillStyle = "#171827"; c.fill()
                        c.shadowBlur = 0; c.shadowOffsetY = 0; c.shadowColor = "transparent"
                        c.clip()
                        c.fillStyle = gradient(0, 101, colors[0], colors[1], colors[2])
                        c.fillRect(0, 0, 256, 154)
                        c.fillStyle = "#a4ffffff"
                        for (let p = 1; p < 55; ++p)
                            c.fillRect((p*237.51)%251, (p*p*17.13)%53, p%3 ? 1 : 1.6, 1)
                        const sun = [58, 146, 193][index]
                        c.fillStyle = "#ffedbf"
                        c.beginPath(); c.arc(sun, 66, side === 0 ? 25 : 13, 0, 2*Math.PI); c.fill()
                        for (let k = 0; k < 3; ++k) {
                            c.fillStyle = colors[3+k]
                            c.beginPath(); c.moveTo(0, 110)
                            for (let x = 0; x <= 256; x += 2) {
                                const d = Math.abs(x-sun)/144
                                const offset = x/28 + k*24.15 + index*2.8
                                const ridge = Math.sin(offset) * 10 + Math.sin(offset*2.3) * 5 +
                                              Math.cos(offset*4.9)*2 + Math.sin(x*1.7)
                                c.lineTo(x, 88 + k*7 + (ridge-32)*d)
                            }
                            c.lineTo(256, 110); c.closePath(); c.fill()
                        }
                        c.fillStyle = gradient(100, 154, colors[3], colors[4], colors[5])
                        c.fillRect(0, 100, 256, 54)
                        for (let i = 0; i < 140; ++i) {
                            const z = i/140
                            const x = sun + Math.sin(i*13.72)*(6+z*35)
                            c.fillStyle = i%2 ? "#88ffdaab" : "#41fff8d1"
                            c.fillRect(x, 100+z*49, 1+(1-z)*6, .8)
                            c.fillStyle = "#1cd4d6ff"
                            c.fillRect((i*171.8)%256, 100+(i*29.1)%54, 2+i%18, .8)
                        }
                        c.beginPath(); c.roundedRect(0.75, 0.75, 254.5, 152.5, 13, 13)
                        c.lineWidth = 1.5; c.strokeStyle = "#65ffffff"; c.stroke()
                    }
                }
            }
            Rectangle {
                id: demo
                objectName: "playDemo"
                z: 3; anchors.centerIn: parent; anchors.verticalCenterOffset: -13
                width: 50; height: width; radius: 25
                color: playHover.hovered ? "#ed251826" : "#aa251826"; border.color: "#dbffffff"; border.width: 1.5
                scale: playHover.hovered ? 1.12 : 1
                Behavior on scale { NumberAnimation { duration: 120 } }
                Accessible.role: Accessible.Button
                Accessible.name: "播放试剪样片"
                Accessible.onPressAction: welcome.playDemo()
                HoverHandler { id: playHover; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: welcome.playDemo() }
                Glyph { anchors.centerIn: parent; kind: "play"; ink: "white"; width: 23 }
            }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: welcome.dragging ? "松开即可播放" : "拖入视频，开始剪辑"
            color: "#f7f7fa"; font { pixelSize: 28; weight: Font.DemiBold }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: "按 G 快剪 5 秒，或用 [ 和 ] 标记起点与终点"
            color: "#b3b8c7"; font.pixelSize: 14
        }
        Item { height: welcome.compact ? 0 : 6; width: 1 }
        Row {
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: 12
            DeckButton { text: "添加视频"; glyph: "add"; keyHint: Qt.platform.os === "osx" ? "⌘O" : "Ctrl+O"; primary: true; height: 44; onClicked: welcome.addFiles() }
            DeckButton { text: "打开目录"; glyph: "open"; keyHint: Qt.platform.os === "osx" ? "⇧⌘O" : "Ctrl+Shift+O"; height: 44; onClicked: welcome.openDirectory() }
        }
        DeckButton {
            anchors.horizontalCenter: parent.horizontalCenter
            quiet: true; text: "试剪样片  ·  暮光航线"; glyph: "play"
            tip: "播放 12 秒海浪声样片，试试缩放波形和拖动标记"; onClicked: welcome.playDemo()
        }
    }
}
