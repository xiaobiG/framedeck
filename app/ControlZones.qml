import QtQuick
import QtQuick.Controls

MouseArea {
    id: pad
    required property bool zones
    required property var player
    signal navigate(int delta)
    signal screenshot()
    acceptedButtons: Qt.LeftButton | Qt.RightButton
    hoverEnabled: true
    preventStealing: true
    property int origin: -1
    property point start
    property bool slid: false
    property bool secondary: false
    readonly property bool dragging: origin === 1 && !secondary
    readonly property int region: origin >= 0 ? origin : zone(mouseX)
    readonly property real progress: Math.max(0, Math.min(1, 1 - mouseY / height))
    readonly property real delta: 4 * progress - 2
    function zone(x) {
        return !zones ? 4 : x < width / 3 ? 0 : x < width / 2 ? 1 : x < width * 2 / 3 ? 2 : 3
    }
    function reset() {
        origin = -1
        preview.stop()
    }
    function seek() { player.jump(progress * player.duration) }
    Timer {
        id: preview
        interval: 80
        onTriggered: if (pad.dragging) pad.seek()
    }
    onPressed: mouse => {
        start = Qt.point(mouse.x, mouse.y)
        origin = zone(mouse.x)
        secondary = mouse.button === Qt.RightButton
        slid = false
        if (dragging) seek()
    }
    onPositionChanged: mouse => {
        if (origin < 0) return
        if (Math.hypot(mouse.x - start.x, mouse.y - start.y) > Qt.styleHints.startDragDistance) slid = true
        if (dragging && !preview.running) preview.start()
    }
    onReleased: mouse => {
        const area = origin
        const finish = dragging && slid
        reset()
        if (area < 0) return
        if (finish) seek()
        if (slid || area !== zone(mouse.x) || !containsMouse) return
        if (secondary) {
            if (area === 3) player.toggle()
            if (area === 1 || area === 2) screenshot()
        } else if (area === 4) player.toggle()
        else if (area === 2 && Math.abs(delta) > 0.001) player.jump(player.displayPosition + delta)
        else if (area === 0 || area === 3) navigate(area === 0 ? -1 : 1)
    }
    onCanceled: reset()
    onEnabledChanged: if (!enabled) reset()
    Rectangle {
        visible: pad.enabled && pad.zones && (pad.containsMouse || pad.pressed)
        x: [0, 2, 3, 4, 0][pad.region] * pad.width / 6
        width: pad.width / (pad.region === 1 || pad.region === 2 ? 6 : 3)
        height: pad.height
        color: pad.pressed ? "#12ffffff" : "#05ffffff"
        opacity: idle.running || pad.pressed ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 150 } }
    }
    Timer { id: idle; interval: 1400 }
    onMouseXChanged: idle.restart()
    onMouseYChanged: idle.restart()
    ToolTip.visible: enabled && zones && containsMouse && !pressed && idle.running
    ToolTip.delay: 520
    ToolTip.text: ["上一条", "上下定位   ·   右键截图",
                   (delta >= 0 ? "+" : "") + delta.toFixed(2) + " 秒   ·   右键截图",
                   "下一条   ·   右键播放 / 暂停", ""][region]
}
