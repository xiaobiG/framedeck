import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

RowLayout {
    id: controls
    required property var player
    required property bool compact
    readonly property bool choosing: rates.visible
    readonly property var speeds: [0.1, 0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 3, 4]
    spacing: compact ? 1 : 4
    function changeSpeed(direction) {
        let index = speeds.indexOf(player.playbackSpeed)
        if (index < 0) index = speeds.indexOf(1)
        player.setSpeed(speeds[Math.max(0, Math.min(speeds.length - 1, index + direction))])
    }
    DeckButton {
        id: speed
        objectName: "speedControl"
        text: controls.player.playbackSpeed + "×"
        Layout.preferredWidth: 66
        tip: "预览倍速   Ctrl + ← / →    原速   Ctrl + 0"
        onClicked: rates.open()
        Popup {
            id: rates
            y: -height - 8
            x: (speed.width - width) / 2
            padding: 6
            focus: true
            modal: true
            background: Rectangle { color: "#22252e"; radius: 12; border.color: "#414552" }
            contentItem: GridLayout {
                columns: 3
                rowSpacing: 3; columnSpacing: 3
                Repeater {
                    model: controls.speeds
                    DeckButton {
                        required property real modelData
                        objectName: "speed_" + modelData
                        Layout.preferredWidth: 68
                        text: modelData + "×"
                        primary: controls.player.playbackSpeed === modelData
                        quiet: true
                        onClicked: {
                            controls.player.setSpeed(modelData)
                            rates.close()
                        }
                    }
                }
            }
        }
    }
    DeckButton {
        objectName: "muteControl"
        glyph: controls.player.muted || !controls.player.soundLevel ? "muted" : "speaker"
        quiet: true
        tip: (controls.player.muted ? "取消静音" : "静音") + "   M"
        onClicked: controls.player.toggleMute()
    }
    Slider {
        id: sound
        objectName: "volumeControl"
        Layout.preferredWidth: controls.compact ? 74 : 108
        implicitHeight: 30
        focusPolicy: Qt.NoFocus
        from: 0; to: 100; stepSize: 1
        Accessible.name: "预览音量"
        Binding on value {
            when: !sound.pressed
            value: controls.player.soundLevel
            restoreMode: Binding.RestoreNone
        }
        onMoved: controls.player.setVolume(value)
        background: Rectangle {
            x: sound.leftPadding; y: (sound.height - height) / 2
            width: sound.availableWidth; height: 4; radius: 2; color: "#424653"
            Rectangle {
                width: sound.visualPosition * parent.width; height: 4; radius: 2
                color: controls.player.muted ? "#737888" : "#e1e4ee"
            }
        }
        handle: Rectangle {
            x: sound.leftPadding + sound.visualPosition * (sound.availableWidth - width)
            y: (sound.height - height) / 2
            width: 11; height: width; radius: 6; color: sound.pressed ? "#ff8269" : "white"
        }
        ToolTip.visible: hovered || pressed
        ToolTip.text: "预览音量 " + Math.round(value) + "%    − / +"
    }
    Text {
        Layout.preferredWidth: 42
        horizontalAlignment: Text.AlignHCenter
        text: controls.player.muted ? "静音" : controls.player.soundLevel + "%"
        color: controls.player.muted ? "#ff9d85" : "#c3c7d3"
        font.pixelSize: 12
    }
}
