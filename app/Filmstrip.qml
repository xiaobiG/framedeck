import QtQuick

Item {
    id: strip
    objectName: "filmstrip"
    required property var mediaPlayer
    required property var slider
    required property var stamp
    required property int revision
    required property int waveHeight
    readonly property color mint: "#81f0d2"
    readonly property string digits: Qt.platform.os === "osx" ? "Menlo" : "Consolas"
    readonly property real duration: slider.total
    readonly property real start: slider.from
    readonly property real span: slider.span
    readonly property real leftTime: dragging === 0 ? candidate : mediaPlayer.markA
    readonly property real rightTime: dragging === 1 ? candidate : mediaPlayer.markB
    function unit(n) { return Math.max(0, Math.min(1, n)) }
    function pixel(time) { return width * unit((time-start)/span) }
    function timeAt(x) { return start + span * unit(x/Math.max(1, width)) }
    readonly property real a: pixel(leftTime)
    readonly property real b: pixel(rightTime)
    readonly property bool selected: leftTime >= 0 && rightTime > leftTime
    property int dragging: -1
    property real candidate: 0
    readonly property bool editing: dragging >= 0
    readonly property bool panning: overview.pressed
    function cancelEdit() { dragging = -1 }
    function move(time) {
        const end = dragging === 1
        if (end && mediaPlayer.markA >= 0 && time <= mediaPlayer.markA) return
        if (!end && mediaPlayer.markB >= 0 && time >= mediaPlayer.markB) return
        candidate = time
    }
    readonly property string key: mediaPlayer.previewKey(mediaPlayer.source)
    readonly property bool inspecting: editing || (hover.hovered && !overview.containsMouse && !panning)
    readonly property real cursor: editing ? pixel(candidate) : Math.max(0, Math.min(width, hover.point.position.x))
    readonly property real target: Math.min(Math.max(0, Math.floor(duration*1000)-1),
                                            Math.floor(timeAt(cursor)*1000))
    property real sample: -1
    property point sampled: Qt.point(0, 0)
    readonly property bool aligned: sampled.x === start && sampled.y === span
    property int count: 0
    readonly property int desired: Math.min(18, Math.max(6, Math.round(width / 87)))
    function refresh() {
        count = 0
        sample = -1
        schedule.restart()
    }
    Component.onCompleted: refresh()
    Connections {
        target: audioEnvelope
        function onChanged() { waveform.requestPaint() }
    }
    onRevisionChanged: refresh()
    onKeyChanged: refresh()
    onDesiredChanged: schedule.restart()
    onStartChanged: { schedule.restart(); waveform.requestPaint() }
    onSpanChanged: { schedule.restart(); waveform.requestPaint() }
    Timer {
        id: schedule
        interval: 140
        onTriggered: {
            strip.sampled = Qt.point(strip.start, strip.span)
            strip.count = strip.key && strip.duration > .001 ? strip.desired : 0
        }
    }
    function url(type, ms) {
        return "image://preview/" + type + "/" + ms + "/" + revision + "/" + key
    }
    function cellUrl(index, ms) {
        // For dense Windows strips decode the visible interval only once.
        // Very narrow views retain accurate individual seeks for frame work.
        const step = sampled.y / count
        if (Qt.platform.os === "windows" && step >= .08 && step <= 1.5 && sampled.y <= 18)
            return url("sheet", [Math.floor(sampled.x*1000), Math.round(sampled.y*1000), count, index].join("-"))
        return url(step < .4 ? "frame" : "strip", ms)
    }
    function tick(time) {
        const text = stamp(time)
        return text.slice(duration >= 3600 ? 0 : 3, span < 12 ? 12 : span < 120 ? 10 : 8)
    }
    Item {
        width: parent.width
        height: 18
        readonly property int sections: Math.max(3, Math.min(12, Math.floor(width/110)))
        Repeater {
            model: parent.sections * 5 + 1
            Rectangle {
                required property int index
                x: Math.round(index * (parent.width-1) / (parent.sections * 5))
                anchors.bottom: parent.bottom
                width: 1; height: index % 5 === 0 ? 10 : 4
                color: index % 5 === 0 ? "#788092" : "#404552"
                Text {
                    visible: index % 5 === 0 && index < parent.parent.sections * 5
                    x: 5; y: -4
                    text: strip.tick(strip.start + strip.span * index / (parent.parent.sections * 5)).replace(/\.0$/, "")
                    font { family: strip.digits; pixelSize: 10 }
                    color: "#a2a9b9"
                }
            }
        }
    }
    Item {
        id: track
        anchors { top: parent.top; topMargin: 21; left: parent.left; right: parent.right; bottom: parent.bottom; bottomMargin: 12 }
        Rectangle { anchors.fill: parent; color: "#252934"; radius: 4 }
        Repeater {
            id: samples
            model: strip.count
            Image {
                required property int index
                objectName: "sample" + index
                readonly property real ms: Math.floor(1000 * (strip.sampled.x + strip.sampled.y *
                                                  (index + .5) / Math.max(1, strip.count)))
                x: Math.round(index * track.width / Math.max(1, strip.count))
                width: Math.max(0, Math.round((index + 1) * track.width / Math.max(1, strip.count)) - x - 1)
                height: Math.max(0, track.height - strip.waveHeight)
                source: strip.count && strip.key ? strip.cellUrl(index, ms) : ""
                fillMode: Image.PreserveAspectCrop; clip: true
                opacity: status === Image.Ready ? (strip.aligned ? .96 : .22) : 0
                Behavior on opacity { NumberAnimation { duration: 120 } }
            }
        }
        Rectangle {
            id: sound
            anchors.bottom: parent.bottom
            width: parent.width; height: strip.waveHeight
            visible: height > 0
            color: "#101e23"
            Rectangle { width: parent.width; height: 1; y: Math.floor(parent.height / 2); color: "#284244" }
            Canvas {
                id: waveform
                objectName: "waveform"
                anchors.fill: parent
                onPaint: {
                    if (!width || !height) return
                    const ctx = getContext("2d")
                    ctx.clearRect(0, 0, width, height)
                    const n = Math.min(4096, Math.ceil(width / 2))
                    const peaks = audioEnvelope.bars(strip.start, strip.start + strip.span, n)
                    let peak = 1
                    for (let i = 0; i < peaks.length; ++i) peak = Math.max(peak, peaks[i])
                    ctx.fillStyle = strip.mint
                    for (let i = 0; i < peaks.length; ++i) {
                        if (!peaks[i]) continue
                        const h = Math.max(1, Math.round((height - 4) * Math.sqrt(peaks[i] / peak)))
                        ctx.fillRect(Math.round(i * width/n), Math.round((height-h)/2), Math.max(1, Math.floor(width/n)-1), h)
                    }
                }
            }
            Rectangle {
                visible: audioEnvelope.loading
                width: strip.pixel(audioEnvelope.coverage * strip.duration)
                height: 1; color: strip.mint
            }
        }
        Rectangle {
            width: strip.selected ? strip.a : parent.width
            height: parent.height; color: strip.selected ? "#a4080a11" : "#18080a11"
        }
        Rectangle {
            visible: strip.selected
            x: strip.b; width: parent.width - x; height: parent.height; color: "#a4080a11"
        }
        Rectangle {
            visible: strip.selected && strip.b > strip.a
            x: strip.a; y: -1
            width: Math.max(1, strip.b - strip.a); height: parent.height + 2
            color: "#0f81f0d2"
            Rectangle { width: parent.width; height: 2; color: strip.mint }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 2; color: strip.mint }
        }
        Repeater {
            model: 2
            Rectangle {
                required property int index
                id: pin
                readonly property real time: index ? strip.rightTime : strip.leftTime
                readonly property bool active: strip.dragging === index
                visible: time >= 0 && time >= strip.start - .000001 && time <= strip.start + strip.span + .000001
                x: (index ? strip.b : strip.a) - 1
                y: -2; width: 3; height: track.height + 4
                color: active || grip.containsMouse ? "white" : strip.mint
                Rectangle {
                    y: (parent.height - height)/2
                    x: parent.index ? 0 : 3 - width
                    width: 15; height: 23; radius: 4; color: parent.color
                    Text {
                        anchors.centerIn: parent; text: pin.index ? "B" : "A"; color: "#082921"
                        font { family: strip.digits; pixelSize: 11; bold: true }
                    }
                }
                MouseArea {
                    id: grip
                    objectName: pin.index ? "gripB" : "gripA"
                    x: pin.index ? -1 : pin.width - width + 1; width: 17; height: parent.height
                    hoverEnabled: true; preventStealing: true
                    cursorShape: Qt.SizeHorCursor
                    property real offset
                    property real original
                    onPressed: mouse => {
                        if (strip.mediaPlayer.busy || strip.slider.pressed) { mouse.accepted = false; return }
                        original = pin.time
                        offset = mapToItem(strip, mouse.x, mouse.y).x - strip.pixel(original)
                        strip.candidate = original
                        strip.dragging = pin.index
                    }
                    onPositionChanged: mouse => {
                        if (pressed && pin.active)
                            strip.move(strip.timeAt(mapToItem(strip, mouse.x, mouse.y).x - offset))
                    }
                    onCanceled: strip.cancelEdit()
                    onReleased: mouse => {
                        if (!pin.active) return
                        const t = strip.timeAt(mapToItem(strip, mouse.x, mouse.y).x - offset)
                        strip.cancelEdit()
                        if (Math.abs(t-original) > .000001) strip.mediaPlayer.moveMark(pin.index === 1, t)
                    }
                }
            }
        }
    }
    Rectangle {
        visible: strip.slider.pressed || (strip.mediaPlayer.displayPosition >= strip.start &&
                                         strip.mediaPlayer.displayPosition <= strip.start + strip.span)
        x: Math.round(strip.slider.visualPosition * parent.width) - 1
        y: 3; width: 2; height: parent.height - 14
        color: "#ff8669"
        Rectangle {
            x: -5; width: 12; height: 10; radius: 3; color: parent.color
            Rectangle { x: 3; y: 5; width: 6; height: 6; rotation: 45; color: parent.color }
        }
        Rectangle { x: 2; width: 1; height: parent.height; color: "#80000000" }
    }
    MouseArea {
        id: overview
        objectName: "overview"
        anchors.bottom: parent.bottom
        width: parent.width; height: 11; hoverEnabled: true
        enabled: strip.slider.zoomed
        cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
        readonly property real thumb: Math.min(width, Math.max(14, width / strip.slider.zoom))
        readonly property real thumbX: (width - thumb) * strip.start / Math.max(.001, strip.duration - strip.span)
        property real anchor
        function pan(x) {
            strip.slider.pan((x - anchor) / Math.max(1, width - thumb) * (strip.duration - strip.span))
        }
        onPressed: mouse => {
            anchor = mouse.x >= thumbX && mouse.x <= thumbX + thumb ? mouse.x - thumbX : thumb/2
            pan(mouse.x)
        }
        onPositionChanged: mouse => { if (pressed) pan(mouse.x) }
        Rectangle {
            y: 5; width: parent.width; height: 4; radius: 2; color: "#313541"
            Rectangle {
                width: parent.width * strip.unit(strip.mediaPlayer.displayPosition / strip.duration)
                height: parent.height; radius: 2; color: "#e77e69"
            }
            Rectangle {
                visible: strip.selected; height: parent.height; radius: 2
                x: parent.width * strip.leftTime / strip.duration
                width: Math.max(0, parent.width * (strip.rightTime - strip.leftTime) / strip.duration)
                color: "#63ab9b"
            }
            Rectangle {
                visible: overview.enabled
                x: overview.thumbX; width: overview.thumb; y: -2; height: 8; radius: 4
                color: "#a4c8d2dc"; border.color: overview.containsMouse ? "white" : "#b2ccdb"
            }
        }
    }
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.NoButton
        onWheel: wheel => {
            const pixel = wheel.pixelDelta.x || wheel.pixelDelta.y
            const d = pixel ? wheel.pixelDelta : wheel.angleDelta
            if (Math.abs(d.x) > Math.abs(d.y))
                strip.slider.pan(strip.start - d.x * strip.span / Math.max(1, width))
            else if (d.y) strip.slider.scaleBy(Math.pow(2, d.y / (pixel ? 210 : 360)), strip.unit(wheel.x/width))
            wheel.accepted = true
        }
    }
    HoverHandler {
        id: hover
        cursorShape: Qt.PointingHandCursor
        onHoveredChanged: {
            strip.sample = -1
            previewDelay.restart()
        }
    }
    onTargetChanged: if (inspecting) previewDelay.restart()
    onInspectingChanged: if (inspecting) previewDelay.restart()
    Timer {
        id: previewDelay
        interval: 65
        onTriggered: strip.sample = strip.inspecting && !strip.slider.pressed ? strip.target : -1
    }
    Rectangle {
        visible: strip.inspecting && !strip.slider.pressed && !strip.editing
        x: strip.cursor; width: 1; height: parent.height - 12; color: "#eeffffff"
    }
    Rectangle {
        id: popup
        objectName: "hoverPreview"
        visible: strip.inspecting && !strip.slider.pressed && strip.count > 0
        readonly property int nearest: Math.min(samples.count - 1,
            Math.floor(strip.cursor / Math.max(1, strip.width) * samples.count))
        readonly property var proxy: visible && nearest >= 0 ? samples.itemAt(nearest) : null
        readonly property bool exact: preview.status === Image.Ready && preview.sourceSize.width > 1
        readonly property bool coarse: strip.aligned && proxy !== null && proxy.status === Image.Ready && proxy.sourceSize.width > 1
        readonly property bool loaded: exact || coarse
        x: Math.max(0, Math.min(strip.cursor - width / 2, parent.width - width))
        y: -height - 8
        width: loaded ? 196 : 128; height: loaded ? 137 : 28
        color: "#101218"; border.color: strip.editing ? strip.mint : "#686f80"; radius: 7
        // Reuse the visible cell's texture during movement. Only a settled
        // pointer requests an accurate preview from the platform provider.
        Image {
            x: 2; y: 2; width: 192; height: 108
            source: popup.coarse ? popup.proxy.source : ""
            visible: !popup.exact
            fillMode: Image.PreserveAspectFit
        }
        Image {
            id: preview
            objectName: "hoverFrame"
            x: 2; y: 2; width: 192; height: 108
            visible: parent.exact
            fillMode: Image.PreserveAspectFit; cache: false
            source: strip.sample === strip.target && strip.sample >= 0 && parent.visible ?
                    strip.url("hover", strip.sample) : ""
        }
        Text {
            anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 6 }
            text: (strip.editing ? (strip.dragging ? "B  " : "A  ") : "") +
                  (popup.coarse && !popup.exact ? "≈ " : "") + strip.stamp(strip.editing ? strip.candidate : strip.target/1000)
            color: strip.editing ? strip.mint : "white"; font { family: strip.digits; pixelSize: 12 }
        }
    }
}
