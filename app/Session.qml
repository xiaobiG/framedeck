import QtQuick

QtObject {
    id: session
    required property bool temporary
    property ListModel entries: ListModel {}
    property int selected: -1
    property int mode: temporary ? 1 : 0
    property real seconds: 0
    property bool paused: false
    property string directory: ""
    property string wanted: ""
    readonly property int count: entries.count
    readonly property string current: selected >= 0 && selected < count ? entries.get(selected).path : ""

    function reset(path) {
        selected = -1
        entries.clear()
        seconds = 0
        paused = false
        mode = temporary ? 1 : 0
        directory = path
        wanted = ""
    }
    function append(paths) {
        const prefix = directory.endsWith("/") ? directory : directory + "/"
        for (const path of paths) {
            const slash = path.lastIndexOf("/")
            const parent = path.slice(0, slash)
            const detail = temporary ? parent : (parent.length < prefix.length ?
                "根目录" : parent.slice(prefix.length))
            entries.append({path: path, filename: path.slice(slash + 1), detail: detail})
            if (wanted && path === wanted) {
                selected = count - 1
                wanted = ""
            }
        }
    }
    function pick(n) {
        if (!count) return
        selected = (n + count) % count
        wanted = ""
        seconds = 0
        paused = false
    }
    function nextAtEnd() {
        if (mode === 0 || count < 2) return selected
        if (mode === 1) return selected + 1
        return selected + 1 + Math.floor(Math.random() * (count - 1))
    }
}
