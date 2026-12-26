import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Deck 1.0

ApplicationWindow {
    id: root
    width: 1240; height: 760
    minimumWidth: 860; minimumHeight: 530
    visible: true
    color: "#101116"
    font.family: "Microsoft YaHei UI"
    title: (player.name ? player.name + "  ·  " : "") + "FrameDeck" +
           (persistentData ? "" : "  ·  临时模式") + (missingTools ? "  ·  工具缺失" : "")

    Session { id: directory; temporary: false }
    Session { id: temporary; temporary: true }
    property Session active: directory
    property bool scanning: false
    property string scanError: ""
    property string summary: ""
    property bool sidebar: true
    property bool settingsReady: false
    property bool userOpened: false
    property bool userPickedOutput: false
    // A slow file check must not undo a later selection or clear operation.
    property int selectionRevision: 0
    property int clearedAt: -1
    readonly property int directoryCount: directory.count
    readonly property int temporaryCount: temporary.count
    readonly property bool isTemporary: active.temporary
    readonly property int index: active.selected
    readonly property int mode: active.mode
    property string folder: defaultClips
    property bool frozen: false
    property string advanceSource: ""
    property string frameDestination: ""
    property bool framePng: false
    property int retryId: -1
    property bool taskOpen: false
    property bool exitAfterTasks: false
    property bool stopping: false
    readonly property int decisions: exports.decisions
    readonly property int taskCount: tasks.count
    readonly property bool closingPrompt: closeDialog.opened
    ListModel { id: tasks }
    property bool overlay: false
    property bool wasMaximized: false
    property bool rendererReady: false
    readonly property bool full: visibility === Window.FullScreen
    readonly property var prefs: prefsMenu.options
    readonly property bool blocked: prefsMenu.visible || tracks.visible || frameFolder.visible || playback.choosing || picker.visible || target.visible || sourceDialog.visible || closeDialog.visible || stopping
    readonly property bool media: player.source.length > 0
    readonly property bool canClip: media && !player.busy && !bar.pressed && !zones.dragging && player.duration > 0
    readonly property bool selectedRange: player.markA >= 0 && player.markB > player.markA
    readonly property string rangeError: !media ? "请先打开视频" :
        player.markA < 0 ? (player.markB < 0 ? "用 [ 和 ] 标记起止帧" : "请标记 A 点") :
        player.markB < 0 ? "请标记 B 点" : !selectedRange ? "B 点须晚于 A 点" : ""
    readonly property string saved: exports.result
    readonly property int pending: exports.pending
    readonly property string lastMessage: exports.message
    readonly property string coral: "#ff8269"
    readonly property string dim: "#a5a9b7"

    function fmt(time) {
        const s = Math.max(0, Math.floor(time))
        function pad(n) { return (n < 10 ? "0" : "") + n }
        return pad(Math.floor(s/3600)) + ":" + pad(Math.floor(s/60)%60) + ":" + pad(s%60)
    }
    function stamp(time) {
        if (time < 0) return "--:--:--.---"
        const ms = Math.round(time * 1000)
        return fmt(ms / 1000) + "." + ("00" + (ms % 1000)).slice(-3)
    }
    function previewNotice(msg) {
        if (full && !overlay) notify(msg)
    }
    function notify(msg) {
        notice.text = msg
        toastTime.restart()
    }
    function acceptFiles(urls) {
        let paths = []
        for (const url of urls) paths.push(player.localPath(url))
        library.add(paths, ++selectionRevision)
    }
    function checkpoint() {
        if (!active.current || active.current !== player.source || player.busy || player.duration <= 0)
            return
        active.seconds = player.position
        active.paused = player.paused
        if (!active.temporary)
            library.save(directory.directory, directory.current, directory.seconds, directory.paused, directory.mode)
    }
    function playActive() {
        if (!rendererReady) return
        if (active.current) player.open(active.current, active.seconds, active.paused)
        else player.clear()
    }
    function switchList(useTemp) {
        ++selectionRevision
        const next = useTemp ? temporary : directory
        if (active === next) return
        checkpoint()
        active = next
        playActive()
    }
    function browse(path, activate) {
        if (!path) return
        userOpened = true
        checkpoint()
        directory.reset(path)
        scanError = ""
        summary = ""
        scanning = true
        if (activate) {
            ++selectionRevision
            active = directory
            sidebar = true
        }
        if (active === directory) player.clear()
        library.browse(path)
    }
    function choose(n, automatic) {
        if (!active.count) return
        if (!automatic) ++selectionRevision
        checkpoint()
        active.pick(n)
        playActive()
    }
    function cycleMode() {
        active.mode = (active.mode + 1) % 3
        checkpoint()
    }
    function removeTemporary(n) {
        if (n < 0 || n >= temporary.count) return
        const old = temporary.selected
        if (n <= old) temporary.selected = -1
        temporary.entries.remove(n)
        if (n < old) temporary.selected = old - 1
        if (n === old) {
            if (temporary.count) temporary.pick(Math.min(n, temporary.count - 1))
            if (active === temporary) playActive()
        }
    }
    function clearTemporary() {
        clearedAt = ++selectionRevision
        temporary.reset("")
        if (active === temporary) player.clear()
    }
    function setOutput(path) {
        userPickedOutput = true
        folder = path
        library.destination(path)
    }

    Component.onCompleted: {
        library.initialize(databaseFile, portableBase)
        if (!persistentData)
            notify("数据目录不可写或已被占用，本次不保存进度、任务和偏好")
        else if (missingTools)
            notify("Tools 缺少 " + missingTools + "，请重新解压完整软件包")
    }
    function toolsReady() {
        if (!missingTools) return true
        notify("Tools 缺少 " + missingTools + "，请重新解压完整软件包后重启")
        return false
    }
    Timer {
        interval: 3000
        repeat: true
        running: root.media && !root.isTemporary && !player.paused
        onTriggered: root.checkpoint()
    }
    Connections {
        target: library
        function onRestored(path, output) {
            root.settingsReady = true
            if (!root.userPickedOutput) root.folder = output || defaultClips
            if (root.userOpened) return
            if (!root.selectionRevision && initialVideos.length) {
                root.active = temporary
                library.add(initialVideos, root.selectionRevision)
            }
            root.browse(initialDirectory || path, false)
        }
        function onWarning(description) { root.notify(description) }
        function onInterrupted(id, record) { exports.recover(id, record) }
        function onBookmark(path, seconds, paused, mode) {
            directory.wanted = path
            directory.seconds = seconds
            directory.paused = paused
            directory.mode = mode
        }
        function onBatch(paths) {
            const waiting = directory.selected < 0
            directory.append(paths)
            if (waiting && !directory.wanted && directory.count) {
                if (directory.selected < 0) directory.pick(0)
                if (root.active === directory) root.playActive()
            }
        }
        function onScanned(skipped, unreadable, error) {
            root.scanning = false
            root.scanError = error
            if (unreadable) root.summary = unreadable + " 项无法读取"
            else if (skipped) root.summary = "已跳过 " + skipped + " 项"
            if (directory.wanted && !error) {
                directory.wanted = ""
                if (directory.count) {
                    directory.pick(0)
                    if (root.active === directory) root.playActive()
                }
                root.notify(directory.count ? "未找到上次播放的文件，已选择第一条" : "未找到上次播放的文件")
            }
        }
        function onImported(paths, skipped, revision) {
            if (revision < root.clearedAt) return
            if (paths.length) {
                const first = temporary.count
                temporary.append(paths)
                if (revision === root.selectionRevision || (root.active === temporary && temporary.selected < 0)) {
                    root.checkpoint()
                    temporary.pick(first)
                    root.active = temporary
                    root.playActive()
                } else if (temporary.selected < 0 && root.active !== temporary) {
                    temporary.pick(first)
                }
            }
            if (skipped) root.notify("已跳过 " + skipped + " 个隐藏、无效或不支持的文件")
        }
    }
    function screenMode() {
        if (full) {
            if (wasMaximized) showMaximized()
            else showNormal()
        } else {
            wasMaximized = visibility === Window.Maximized
            overlay = false
            showFullScreen()
        }
    }
    function quick(copy = false, advance = false) {
        if (blocked) return
        if (!copy && !toolsReady()) return
        const shot = copy && media && !player.busy ? {path: player.source, time: 0} :
            canClip ? player.snapshot() : null
        if (!shot || !shot.path) {
            notify(media ? "正在定位画面，请稍后再试" : "请先打开视频")
            return
        }
        if (!exports.capture(shot.path, active.directory, shot.time, copy)) {
            notify(exports.message)
            return
        }
        if (copy) saveCaptured(advance ? shot.path : "")
        else configureClip()
    }
    function mark(end, toEnd = false) {
        if (!canClip) return notify(media ? "请等待画面定位完成" : "请先打开视频")
        if (notice.text === rangeError || notice.text === player.precisionError) toastTime.stop()
        player.mark(end, toEnd)
        previewNotice((end ? "B　" : "A　") + stamp(end ? player.markB : player.markA))
    }
    function loop() {
        if (!selectedRange) return notify(rangeError)
        player.toggleLoop()
        previewNotice(player.looping ? "循环　" + stamp(player.markA) + " – " + stamp(player.markB) : "已停止区间循环")
    }
    function screenshot() {
        if (blocked) return
        if (!canClip) return notify(media ? "请等待画面定位完成" : "请先打开视频")
        if (player.frameBusy) return notify("上一张截图还在保存，请稍后再试")
        if (folder === defaultClips && !player.prepareClips()) return notify("无法创建 Clips，请更改保存目录")
        frameDestination = folder
        framePng = prefs.png
        player.captureFrame()
    }
    function precise() {
        if (blocked) return
        if (!toolsReady()) return
        if (rangeError || player.precisionError) return notify(player.precisionError || rangeError)
        if (!canClip || !player.snapshot().path) return notify("正在定位画面，请稍后再试")
        if (!exports.capture_range(player.source, active.directory, player.markA, player.markB))
            return notify(exports.message)
        configureClip()
    }
    function configureClip() {
        const options = player.exportTracks()
        exports.configure_recovery(options.videoStream, prefs.automatic, prefs.rescue)
        if (prefs.automatic) {
            submitClip(options.selected >= 0 ? options.audio[options.selected].stream : -2)
        } else if (options.audio.length > 1 || options.subtitles > 0) {
            tracks.info = options
            soundtrack.currentIndex = options.audio.length ? Math.max(0, options.selected) : -1
            tracks.open()
        } else submitClip(-2)
    }
    function submitClip(stream) {
        exports.configure_export(prefs.sdr, prefs.hardware, prefs.smart, prefs.output, stream)
        saveCaptured("")
    }
    function saveCaptured(advance) {
        if (folder === defaultClips && !player.prepareClips()) {
            exports.discard()
            return notify("无法创建 Clips，请更改保存目录")
        }
        frozen = true
        advanceSource = advance
        if (!folder) target.open()
        else enqueue()
    }
    function enqueue() {
        const accepted = exports.submit(folder)
        frozen = false
        if (accepted && advanceSource && advanceSource === active.current && !isTemporary && active.count > 1)
            choose(index + 1)
        advanceSource = ""
        notify(exports.message)
    }
    function rowFor(id) {
        for (let i = 0; i < tasks.count; ++i)
            if (tasks.get(i).key === id) return i
        return -1
    }
    function taskStatus(id) {
        let i = rowFor(id)
        return i < 0 ? "" : JSON.parse(tasks.get(i).payload).status
    }
    function revealFile(path) {
        const slash = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"))
        if (slash < 0 || !player.showFolder(path.slice(0, slash + 1)))
            notify("无法打开所在目录，请检查文件是否已移动")
    }
    Connections {
        target: exports
        function onJournal(key, record) { library.track(key, record) }
        function onUpdated(row) {
            const job = JSON.parse(row)
            let i = root.rowFor(job.taskId)
            if (i < 0) {
                tasks.insert(0, {key: job.taskId, payload: row})
                i = 0
            } else tasks.setProperty(i, "payload", row)
            if (job.decision || job.interrupted || job.failed) {
                root.taskOpen = true
                drawer.reveal(i)
                if (!root.stopping) root.exitAfterTasks = false
            }
        }
        function onRemoved(id) {
            const i = root.rowFor(id)
            if (i >= 0) tasks.remove(i)
        }
    }
    onPendingChanged: {
        if (!pending && exitAfterTasks) Qt.callLater(function() { if (!root.pending) root.close() })
    }
    onClosing: close => {
        if (pending > 0) {
            close.accepted = false
            if (!stopping) closeDialog.open()
        }
    }
    onLastMessageChanged: if (lastMessage) notify(lastMessage)

    FolderDialog {
        id: frameFolder
        title: "选择截图目录，取消则仅复制"
        onAccepted: {
            root.setOutput(player.localPath(selectedFolder))
            player.saveFrame(root.folder, root.framePng)
        }
        onRejected: player.saveFrame("", root.framePng)
    }
    Preferences {
        id: prefsMenu
        destination: root.folder
        onPickFolder: { prefsMenu.close(); target.open() }
        onOpenData: if (!player.showFolder(dataDirectory)) root.notify("无法打开数据目录")
        x: root.width - width - 18
        y: Math.max(4, Math.min(header.height + 6, root.height - height - 6))
    }
    Shortcut { sequence: "S"; autoRepeat: false; enabled: !root.blocked; onActivated: root.screenshot() }
    FileDialog {
        id: picker
        title: "打开本地视频"
        fileMode: FileDialog.OpenFiles
        nameFilters: ["视频文件 (*.mp4 *.m4v *.mkv *.mov *.webm *.avi *.ts *.mts *.m2ts *.mpg *.mpeg *.flv *.wmv *.ogv *.3gp *.3g2 *.vob *.asf *.mxf *.f4v *.divx *.m2v *.mjpeg *.rm *.rmvb)", "所有文件 (*)"]
        onAccepted: root.acceptFiles(selectedFiles)
    }
    FolderDialog {
        id: sourceDialog
        title: "打开视频目录"
        onAccepted: root.browse(player.localPath(selectedFolder), true)
    }
    FolderDialog {
        id: target
        title: root.retryId >= 0 ? "为此任务选择新目录" : "选择保存目录"
        onRejected: {
            exports.discard()
            root.frozen = false
            root.advanceSource = ""
            root.retryId = -1
        }
        onAccepted: {
            const path = player.localPath(selectedFolder)
            if (root.retryId >= 0) {
                if (path) exports.retry(root.retryId, path)
                root.retryId = -1
            } else {
                root.setOutput(path)
                if (root.frozen && root.folder) root.enqueue()
            }
        }
    }
    Shortcut { sequence: "Ctrl+O"; enabled: !root.blocked; onActivated: picker.open() }
    Shortcut { sequence: "Ctrl+Shift+O"; enabled: !root.blocked; onActivated: sourceDialog.open() }
    Shortcut { sequence: "Ctrl+B"; enabled: !root.full && !root.blocked; onActivated: root.sidebar = !root.sidebar }
    Shortcut { sequence: "Ctrl+1"; enabled: !root.blocked; onActivated: root.switchList(false) }
    Shortcut { sequence: "Ctrl+2"; enabled: !root.blocked; onActivated: root.switchList(true) }
    Shortcut { sequence: "G"; autoRepeat: false; enabled: !root.blocked; onActivated: root.quick() }
    Shortcut { sequence: "F"; autoRepeat: false; enabled: !root.blocked; onActivated: root.screenMode() }
    Shortcut { sequence: "Esc"; enabled: (root.full || root.taskOpen) && !root.blocked; onActivated: {
        if (root.taskOpen) root.taskOpen = false
        else root.screenMode()
    } }
    Shortcut { sequence: "C"; autoRepeat: false; enabled: root.full && !root.blocked; onActivated: root.overlay = !root.overlay }
    Shortcut { sequence: "T"; autoRepeat: false; enabled: !root.blocked; onActivated: root.taskOpen = !root.taskOpen }
    Shortcut { sequence: "F4"; autoRepeat: false; enabled: !root.blocked; onActivated: root.quick(true) }
    Shortcut { sequence: ","; enabled: root.canClip && !root.blocked; onActivated: player.step(false) }
    Shortcut { sequence: "."; enabled: root.canClip && !root.blocked; onActivated: player.step(true) }
    Shortcut { sequence: "["; autoRepeat: false; enabled: !root.blocked; onActivated: root.mark(false) }
    Shortcut { sequence: "]"; autoRepeat: false; enabled: !root.blocked; onActivated: root.mark(true) }
    Shortcut { sequence: "Ctrl+]"; autoRepeat: false; enabled: !root.blocked; onActivated: root.mark(true, true) }
    Shortcut { sequence: "L"; autoRepeat: false; enabled: !root.blocked; onActivated: root.loop() }
    Shortcut { sequence: "F5"; autoRepeat: false; enabled: !root.blocked; onActivated: root.precise() }
    Shortcut { sequence: "M"; autoRepeat: false; enabled: !root.blocked; onActivated: player.toggleMute() }
    Shortcut { sequences: ["+", "="]; enabled: !root.blocked; onActivated: player.adjustVolume(5) }
    Shortcut { sequence: "-"; enabled: !root.blocked; onActivated: player.adjustVolume(-5) }
    Shortcut { sequence: "Ctrl+Left"; enabled: !root.blocked; onActivated: playback.changeSpeed(-1) }
    Shortcut { sequence: "Ctrl+Right"; enabled: !root.blocked; onActivated: playback.changeSpeed(1) }
    Shortcut { sequence: "Ctrl+0"; enabled: !root.blocked; onActivated: player.setSpeed(1) }
    Shortcut { sequence: "K"; autoRepeat: false; enabled: !root.blocked; onActivated: player.toggle() }
    Shortcut { sequence: "Space"; autoRepeat: false; enabled: !root.blocked; onActivated: {
        if (root.isTemporary) player.toggle()
        else root.quick(true, true)
    } }
    Shortcut { sequence: "Down"; enabled: !root.blocked; onActivated: root.choose(root.index + 1) }
    Shortcut { sequence: "Up"; enabled: !root.blocked; onActivated: root.choose(root.index - 1) }
    Shortcut { sequence: "Left"; enabled: !root.blocked; onActivated: player.jump(Math.random() * player.displayPosition) }
    Shortcut { sequence: "Right"; enabled: !root.blocked; onActivated: player.jump(player.displayPosition + Math.random() * (player.duration - player.displayPosition)) }

    Rectangle {
        id: header
        visible: !root.full
        color: "#191b22"
        height: visible ? 64 : 0
        anchors { left: parent.left; right: parent.right; top: parent.top }
        RowLayout {
            anchors { fill: parent; leftMargin: 21; rightMargin: 18 }
            spacing: 10
            DeckButton { quiet: true; glyph: "panel"; tip: "切换播放列表   Ctrl + B"; onClicked: root.sidebar = !root.sidebar }
            Glyph { kind: "brand"; ink: root.coral; implicitWidth: 31 }
            Text { text: "FrameDeck"; color: "#f5f6fa"; font { family: "Segoe UI"; pixelSize: 21; weight: Font.DemiBold } }
            Rectangle { color: "#353841"; implicitWidth: 1; implicitHeight: 20; Layout.leftMargin: 10; Layout.rightMargin: 10 }
            Text {
                Layout.fillWidth: true; elide: Text.ElideMiddle; textFormat: Text.PlainText
                text: player.name || "本地视频"
                color: root.media ? "#e6e7eb" : root.dim
                font.pixelSize: 14
            }
            Text {
                visible: root.index >= 0
                text: (root.index + 1) + " / " + root.active.count
                color: root.dim; font { family: "Consolas"; pixelSize: 14 }
            }
            DeckButton {
                visible: !persistentData || !!missingTools
                text: !persistentData ? "临时模式" : "工具缺失"
                tip: !persistentData ? "本次不保存进度、任务和偏好" : "请重新解压完整软件包"
                onClicked: if (!persistentData) root.notify("请关闭其他实例或把软件移动到可写目录后重启")
                           else root.toolsReady()
            }
            DeckButton { objectName: "settingsButton"; text: "设置 · " + root.prefs.formatName; quiet: true; tip: "切换输出格式、编码方式和画面操作"; onClicked: prefsMenu.open() }
            DeckButton { text: "打开目录"; glyph: "open"; tip: "递归浏览视频   Ctrl + Shift + O"; onClicked: sourceDialog.open() }
            DeckButton { text: "添加视频"; glyph: "add"; tip: "添加到临时列表   Ctrl + O"; onClicked: picker.open() }
        }
        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: "#272a33" }
    }

    Playlist {
        id: playlist
        objectName: "playlist"
        visible: !root.full && root.sidebar
        anchors { left: parent.left; top: header.bottom; bottom: dock.top }
        width: visible ? Math.max(246, Math.min(334, root.width * 0.24)) : 0
        session: root.active
        directoryCount: directory.count
        temporaryCount: temporary.count
        error: root.scanError
        scanning: root.scanning
        summary: root.summary
        onSwitchRequested: useTemp => root.switchList(useTemp)
        onSelected: n => root.choose(n)
        onRemoveRequested: n => root.removeTemporary(n)
        onClearRequested: root.clearTemporary()
        onRescan: root.browse(directory.directory, true)
    }
    Item {
        id: stage
        anchors { top: header.bottom; bottom: parent.bottom; left: playlist.right; right: parent.right }
        anchors.bottomMargin: root.full ? 0 : dock.height
        VideoSurface {
            id: player
            objectName: "player"
            anchors.fill: parent
            onInitialized: {
                root.rendererReady = true
                root.playActive()
            }
            onReachedEnd: if (root.active.current === player.source) root.choose(root.active.nextAtEnd(), true)
            onFrameReady: {
                if (!root.frameDestination) frameFolder.open()
                else player.saveFrame(root.frameDestination, root.framePng)
            }
            onFrameSaved: message => { root.frameDestination = ""; root.notify(message) }
            onFileReset: { zones.reset(); bar.resetDrag() }
            onChanged: {
                if (root.media && !busy && root.prefs.zones && !root.prefs.introduced) {
                    root.prefs.introduced = true
                    root.notify("左右切换视频    中间定位 / 微调    中间右键截图    右侧右键暂停")
                }
                if (root.media && !root.isTemporary && !busy &&
                    (paused !== directory.paused || (paused && position !== directory.seconds)))
                    root.checkpoint()
            }
            onControlsChanged: root.previewNotice(playbackSpeed + "×　" + (muted ? "静音" : "音量 " + soundLevel + "%"))
            onProblem: description => root.notify(description)
        }
        ControlZones {
            id: zones
            objectName: "zones"
            anchors.fill: parent
            enabled: root.media && !root.blocked
            zones: root.prefs.zones
            player: player
            onNavigate: delta => {
                if (root.active.count > 1)
                    root.choose(root.mode === 2 ? root.active.nextAtEnd() : root.index + delta)
            }
            onScreenshot: root.screenshot()
        }
        Rectangle {
            visible: !root.media
            anchors.fill: parent
            color: "#101116"
            Rectangle {
                anchors.fill: parent; anchors.margins: 20
                color: drop.containsDrag ? "#241c1e" : "#13151b"
                radius: 14; border.width: 1
                border.color: drop.containsDrag ? root.coral : "#292c35"
                Column {
                    anchors.centerIn: parent; spacing: 15
                    Rectangle {
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: 74; height: 60; radius: 14
                        color: "#332328"; border.color: "#603c3c"
                        Glyph { anchors.centerIn: parent; kind: "play"; ink: root.coral; width: 29; height: 29 }
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: drop.containsDrag ? "松开以播放" :
                            root.active.current ? "当前视频无法播放" :
                            root.isTemporary ? "拖入视频即可播放" :
                            root.scanning ? "正在查找视频…" : root.scanError ? "目录不可用" :
                            directory.directory ? "目录中没有可播放的视频" : "打开目录或拖入视频"
                        color: "#f4f4f7"; font { pixelSize: 23; weight: Font.DemiBold }
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: root.active.current ? "请检查文件或选择其他视频" :
                            !root.isTemporary && root.scanError ? "请重新选择视频目录" :
                            "支持多选    ·    按 G 保存当前画面前 2 秒和后 3 秒"
                        color: root.dim; font.pixelSize: 14
                    }
                    Item { width: 1; height: 1 }
                    DeckButton {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: root.active.current ? "重试播放" : root.isTemporary ? "添加视频" : "打开目录"
                        glyph: root.active.current ? "refresh" : "open"; primary: true; width: 146; height: 43
                        onClicked: root.active.current ? root.playActive() : root.isTemporary ? picker.open() : sourceDialog.open()
                    }
                }
            }
        }
        BusyIndicator { anchors.centerIn: parent; running: player.busy && player.duration === 0 }
    }

    Connections {
        target: Qt.application
        function onStateChanged() {
            if (Qt.application.state !== Qt.ApplicationActive) { zones.reset(); bar.resetDrag() }
        }
    }
    Rectangle {
        id: dock
        objectName: "dock"
        visible: !root.full || root.overlay
        readonly property real dx: Math.max(0, parent.width - width)
        readonly property real dy: Math.max(0, parent.height - height)
        x: root.full ? Math.min(dx, Math.max(0, dx * root.prefs.dockX)) : 0
        y: root.full ? Math.max(0, root.prefs.dockY < 0 ? dy - 30 : Math.min(dy, dy * root.prefs.dockY)) : dy
        width: root.full ? Math.min(parent.width, Math.max(860, parent.width - 64), 1000) : parent.width
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; hoverEnabled: true }
        MouseArea {
            objectName: "dockGrip"
            visible: root.full
            anchors.horizontalCenter: parent.horizontalCenter
            width: 140; height: 14
            cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
            property point start
            onPressed: mouse => start = Qt.point(mouse.x, mouse.y)
            onPositionChanged: mouse => {
                if (!pressed) return
                if (dock.dx) root.prefs.dockX = Math.max(0, Math.min(1, (dock.x + mouse.x - start.x) / dock.dx))
                if (dock.dy) root.prefs.dockY = Math.max(0, Math.min(1, (dock.y + mouse.y - start.y) / dock.dy))
            }
            Rectangle { anchors.centerIn: parent; width: 66; height: 4; radius: 2; color: "#787d8c" }
        }
        readonly property bool compact: width < 1140
        height: 166; radius: root.full ? 16 : 0
        color: root.full ? "#ef181a21" : "#191b22"
        border.width: root.full ? 1 : 0; border.color: "#484952"
        RowLayout {
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 22; topMargin: 10 }
            spacing: 15
            Text { text: root.stamp(bar.pressed ? bar.value : player.displayPosition); font { family: "Consolas"; pixelSize: 14 } color: "#edf0f5" }
            Slider {
                id: bar
                objectName: "scrubber"
                property real requested: -1
                Layout.fillWidth: true; implicitHeight: 28
                enabled: player.duration > 0
                focusPolicy: Qt.NoFocus
                from: 0; to: Math.max(0.001, player.duration)
                Binding on value {
                    when: !bar.pressed
                    value: player.displayPosition
                    restoreMode: Binding.RestoreNone
                }
                live: true
                property bool tracking: false
                function resetDrag() { tracking = false; requested = -1; dragPreview.stop() }
                Timer {
                    id: dragPreview
                    interval: 80
                    onTriggered: if (bar.tracking && bar.requested >= 0) player.jump(bar.requested)
                }
                onMoved: if (pressed && tracking) {
                    requested = bar.value
                    if (!dragPreview.running) dragPreview.start()
                }
                onPressedChanged: {
                    if (pressed) tracking = enabled
                    else {
                        if (tracking && enabled && requested >= 0) player.jump(requested)
                        resetDrag()
                    }
                }
                background: Rectangle {
                    x: bar.leftPadding; y: (bar.height - height)/2
                    width: bar.availableWidth; height: 4; radius: 2; color: "#383c46"
                    Rectangle { width: bar.visualPosition * parent.width; height: 4; radius: 2; color: root.coral }
                    function point(time) { return bar.handle.width / 2 + (width - bar.handle.width) * time / bar.to }
                    Rectangle {
                        visible: root.selectedRange
                        x: parent.point(player.markA); width: Math.max(1, parent.point(player.markB) - x)
                        y: -3; height: 10; radius: 2; color: "#a14fd5c2"
                    }
                    Repeater {
                        model: [player.markA, player.markB]
                        Rectangle {
                            required property real modelData
                            required property int index
                            visible: modelData >= 0
                            x: parent.point(modelData) - 1; y: -7; height: 18; width: 2
                            color: "#8ae5d7"
                            Rectangle { width: 6; height: 3; color: parent.color; x: parent.index ? -4 : 0 }
                        }
                    }
                }
                handle: Rectangle {
                    x: bar.leftPadding + bar.visualPosition * (bar.availableWidth-width)
                    y: (bar.height-height)/2
                    width: 13; height: width; radius: 7; color: bar.pressed ? "white" : root.coral
                }
            }
            Text { text: root.stamp(player.duration); font { family: "Consolas"; pixelSize: 14 } color: root.dim }
        }
        RowLayout {
            anchors { left: parent.left; right: parent.right; top: parent.top; topMargin: 45; leftMargin: 16; rightMargin: 18 }
            spacing: dock.compact ? 5 : 7
            DeckButton { quiet: true; glyph: "back"; tip: "上一条   ↑"; enabled: root.active.count > 1; onClicked: root.choose(root.index - 1) }
            DeckButton { glyph: player.paused || !root.media ? "play" : "pause"; tip: "播放 / 暂停   K"; enabled: root.media; onClicked: player.toggle() }
            DeckButton { quiet: true; glyph: "next"; tip: "下一条   ↓"; enabled: root.active.count > 1; onClicked: root.choose(root.index + 1) }
            DeckButton {
                objectName: "modeControl"
                readonly property string label: ["单条循环", "列表循环", "随机播放"][root.mode]
                quiet: true; glyph: "repeat"; text: dock.width < 965 ? "" : label
                tip: label + "，点击切换播放模式"; onClicked: root.cycleMode()
            }
            PlaybackControls { id: playback; player: player; compact: dock.compact }
            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 4; visible: dock.width >= 980 || root.pending > 0; color: root.dim; font.pixelSize: 13; elide: Text.ElideRight
                text: dock.width < 980 && root.pending ? exports.progress + "%" : root.decisions ? root.decisions + " 项待选择保存方式" :
                      root.pending ? "处理中  ·  " + exports.progress + "%" :
                      root.media ? ((player.decoder && player.decoder !== "no" ? "硬解  " + player.decoder : "软件解码") +
                                   "     掉帧  " + (player.drops + player.decoderDrops)) : "↑ ↓   切换视频      F   全屏"
            }
            Item { visible: dock.width < 980 && !root.pending; Layout.fillWidth: true }
            DeckButton { quiet: true; glyph: "open"; text: dock.compact ? "" : root.folder ? "更改目录" : "保存到"; tip: root.folder || "选择保存目录"; onClicked: target.open() }
            DeckButton { quiet: true; glyph: "copy"; text: dock.compact ? "" : "复制"; tip: "复制原文件   F4"; enabled: root.media && !player.busy; onClicked: root.quick(true) }
            DeckButton { glyph: "cut"; primary: true; text: "快速片段"; keyHint: "G"; tip: root.prefs.formatName + " · 前 2 秒与后 3 秒，优先对齐关键帧直拷"; enabled: root.canClip; onClicked: root.quick() }
            DeckButton { objectName: "tasksButton"; glyph: "tasks"; text: root.pending ? "任务 " + root.pending : "任务"; tip: "文件任务   T"; onClicked: root.taskOpen = !root.taskOpen }
            DeckButton { quiet: true; glyph: root.full ? "shrink" : "expand"; tip: "全屏   F"; onClicked: root.screenMode() }
        }
        RowLayout {
            anchors { left: parent.left; right: parent.right; top: parent.top; topMargin: 90; leftMargin: 16; rightMargin: 18 }
            spacing: dock.compact ? 4 : 7
            DeckButton { objectName: "stepBack"; quiet: true; glyph: "stepBack"; enabled: root.canClip; tip: "暂停并退一帧   ,"; onClicked: player.step(false) }
            DeckButton { objectName: "stepNext"; quiet: true; glyph: "stepNext"; enabled: root.canClip; tip: "暂停并进一帧   ."; onClicked: player.step(true) }
            Repeater {
                model: 2
                DeckButton {
                    required property int index
                    readonly property real time: index ? player.markB : player.markA
                    objectName: index ? "setB" : "setA"
                    Layout.preferredWidth: dock.compact ? 139 : 161
                    enabled: root.canClip
                    text: (index ? "B   " : "A   ") + (time >= 0 ? root.stamp(time) : index ? "标记终点" : "标记起点")
                    keyHint: time >= 0 ? "" : index ? "]" : "["
                    tip: index ? "设为结束帧（不包含）   ]     设到片尾   Ctrl + ]" : "设为起始帧（包含）   ["
                    onClicked: root.mark(index === 1)
                }
            }
            DeckButton {
                objectName: "loopControl"; primary: player.looping
                text: player.looping ? "停止循环" : "循环"; keyHint: "L"
                enabled: (root.canClip || player.looping) && root.selectedRange
                tip: "循环预览 A 到 B   L"; onClicked: root.loop()
            }
            DeckButton {
                objectName: "clearSelection"; quiet: true; glyph: "close"; tip: "清除 A、B 和循环"
                enabled: player.markA >= 0 || player.markB >= 0
                onClicked: player.resetSelection()
            }
            Text {
                Layout.fillWidth: true; Layout.leftMargin: 5
                elide: Text.ElideRight; font.pixelSize: 13
                color: player.precisionError || (player.markB >= 0 && player.markA >= 0 && !root.selectedRange) ?
                    "#ffb38a" : root.selectedRange ? "#8ae5d7" : root.dim
                text: player.precisionError || root.rangeError ||
                      (root.stamp(player.markB - player.markA) + (dock.compact ? "" : "    ·    不含终点帧"))
            }
            DeckButton {
                objectName: "exportRange"; text: "精确导出"; keyHint: "F5"
                tip: root.prefs.smart ? "按原速和原音量精剪，优先复制兼容的完整帧组" : "按原速和原音量精剪，选区整段重编码"
                enabled: root.canClip && root.selectedRange && !player.precisionError
                onClicked: root.precise()
            }
        }
        Text {
            anchors { left: parent.left; leftMargin: 23; right: parent.right; rightMargin: 22; bottom: parent.bottom; bottomMargin: 11 }
            color: root.dim; font.pixelSize: 12; elide: Text.ElideMiddle; textFormat: Text.PlainText
            text: root.full ? "C   隐藏剪辑条       T   任务       Esc   退出全屏" :
                (root.isTemporary ? "空格   播放 / 暂停" : "空格   复制并预览下一条     K   播放 / 暂停") +
                (root.folder ? "       ·       保存到    " + root.folder : "       ·       保存到 Clips")
        }
    }

    Tasks {
        id: drawer
        objectName: "drawer"
        visible: root.taskOpen
        anchors { top: header.bottom; right: parent.right; bottom: root.full ? parent.bottom : dock.top; margins: 12 }
        anchors.bottomMargin: root.full && root.overlay && dock.y > 320 ? root.height - dock.y + 10 : 10
        width: Math.min(root.width - 24, 466)
        rows: tasks
        queue: exports
        onDismiss: root.taskOpen = false
        onLocate: path => root.revealFile(path)
        onRetarget: taskId => {
            root.retryId = taskId
            target.open()
        }
    }
    Dialog {
        id: tracks
        anchors.centerIn: parent
        modal: true; focus: true
        width: 430; padding: 22
        property var info: ({audio: [], subtitles: 0})
        onRejected: exports.discard()
        onAccepted: root.submitClip(info.audio.length ? info.audio[soundtrack.currentIndex].stream : -1)
        background: Rectangle { color: "#20232c"; radius: 14; border.color: "#414450" }
        contentItem: ColumnLayout {
            spacing: 16
            Text { text: "确认导出轨道 · " + root.prefs.formatName; font { pixelSize: 17; weight: Font.DemiBold } color: "white" }
            ComboBox {
                id: soundtrack
                objectName: "soundtrack"
                Layout.fillWidth: true
                visible: count > 0
                model: tracks.info.audio
                textRole: "label"
                palette.button: "#2e323c"
                palette.buttonText: "#f1f2f7"
                palette.window: "#23262f"
                palette.text: "#f1f2f7"
                palette.highlight: "#79463f"
                palette.highlightedText: "white"
            }
            Text {
                Layout.fillWidth: true; wrapMode: Text.Wrap; color: root.dim; font.pixelSize: 14
                text: (soundtrack.count > 1 ? "只导出选中的一条音轨。" : "") +
                      (tracks.info.subtitles ? "片段不包含 " + tracks.info.subtitles + " 条内嵌字幕。" : "") +
                      "如需保留全部轨道，可取消后按 F4 复制原文件。"
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                DeckButton { text: "取消"; quiet: true; onClicked: tracks.reject() }
                DeckButton {
                    objectName: "confirmTracks"; text: "导出片段"; primary: true
                    enabled: !soundtrack.count || (soundtrack.currentIndex >= 0 && tracks.info.audio[soundtrack.currentIndex].stream >= 0)
                    onClicked: tracks.accept()
                }
            }
        }
    }
    Dialog {
        id: closeDialog
        anchors.centerIn: parent
        modal: true
        width: 484; padding: 22
        background: Rectangle { color: "#20232c"; radius: 14; border.color: "#414450" }
        contentItem: ColumnLayout {
            spacing: 18
            Text {
                text: root.pending ? "还有 " + root.pending + " 个任务未完成" : "所有任务已结束"
                font { pixelSize: 18; weight: Font.DemiBold }
                color: "#f5f6fa"
            }
            Text {
                text: root.decisions ? "存在待选择的片段，请返回任务列表处理，或取消后退出。" :
                    "取消只会清理未完成的输出，已保存的文件会保留。"
                Layout.fillWidth: true; wrapMode: Text.Wrap; color: root.dim; font.pixelSize: 13
            }
            RowLayout {
                Layout.fillWidth: true
                DeckButton { objectName: "exitReturn"; quiet: true; text: "返回"; onClicked: closeDialog.close() }
                Item { Layout.fillWidth: true }
                DeckButton {
                    objectName: "exitCancel"; text: "取消任务并退出"; visible: root.pending > 0
                    onClicked: {
                        root.stopping = true
                        root.exitAfterTasks = true
                        closeDialog.close()
                        exports.cancel_all()
                    }
                }
                DeckButton {
                    objectName: "exitWait"; text: root.pending ? "完成后退出" : "退出"
                    primary: true; enabled: !root.decisions
                    onClicked: {
                        closeDialog.close()
                        if (root.pending) root.exitAfterTasks = true
                        else root.close()
                    }
                }
            }
        }
    }
    Rectangle {
        id: toast
        visible: toastTime.running
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom }
        anchors.bottomMargin: dock.visible && dock.y >= 90 ? root.height - dock.y + 20 : 28
        color: "#f0232630"; radius: 11; border.color: "#424550"
        anchors.horizontalCenterOffset: drawer.visible ? -drawer.width / 2 : 0
        width: Math.min(root.width - 60 - (drawer.visible ? drawer.width : 0), notice.implicitWidth + 40 + (locate.visible ? 128 : 0)); height: 54
        Text {
            id: notice
            anchors { left: parent.left; leftMargin: 18; verticalCenter: parent.verticalCenter }
            textFormat: Text.PlainText; color: "white"; font.pixelSize: 14
            elide: Text.ElideMiddle; width: parent.width - 36 - (locate.visible ? 128 : 0)
        }
        DeckButton {
            id: locate
            visible: notice.text.startsWith("已保存") && root.saved.length > 0
            anchors { right: parent.right; rightMargin: 10; verticalCenter: parent.verticalCenter }
            quiet: true; text: "打开所在目录"
            onClicked: root.revealFile(root.saved)
        }
    }
    Timer { id: toastTime; interval: 4400 }
    DropArea {
        id: drop
        anchors.fill: parent
        onDropped: event => {
            if (event.hasUrls && !root.blocked) {
                root.acceptFiles(event.urls)
                event.acceptProposedAction()
            }
        }
    }
}
