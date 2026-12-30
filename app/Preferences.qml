import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtCore

Popup {
    id: menu
    focus: true
    modal: true
    dim: false
    width: 450
    readonly property bool compact: Qt.platform.os === "windows" && (parent?.height ?? 760) < 590
    padding: compact ? 10 : 14
    property alias options: prefs
    signal openData()
    signal openUpdates()
    signal pickFolder()
    signal resetFolder()
    required property string destination
    property bool advanced: false
    onClosed: advanced = false
    QtObject {
        id: prefs
        property bool automatic: true
        property bool rescue: true
        property bool zones: true
        property bool introduced: false
        property bool png: false
        property bool sdr: false
        property bool hardware: Qt.platform.os === "osx"
        property bool filmstrip: true
        property bool smart: true
        property int output: 0
        property int volume: 100
        property bool muted: false
        property real speed: 1
        readonly property string formatName: ["MP4", "MKV", "WebM"][output]
        property real dockX: 0.5
        property real dockY: -1
    }
    // A Settings object with an empty location would use the registry.
    Component {
        id: settingsFactory
        Settings { location: settingsPath }
    }
    Component.onCompleted: {
        if (!persistentData) return
        const store = settingsFactory.createObject(menu)
        for (const key of ["automatic", "rescue", "zones", "introduced", "png", "sdr", "hardware",
                           "filmstrip", "smart", "output", "dockX", "dockY", "volume", "muted", "speed"]) {
            const value = store.value(key, prefs[key])
            const number = Number(value)
            if (typeof prefs[key] === "boolean") prefs[key] = value === true || value === "true"
            else if (key === "output") prefs.output = [0, 1, 2].includes(number) ? number : 0
            else if (key === "volume") prefs.volume = Number.isInteger(number) && number >= 0 && number <= 100 ? number : 100
            else if (key === "speed") prefs.speed = number >= .1 && number <= 4 ? number : 1
            else if (isFinite(number)) prefs[key] = number
            prefs[key + "Changed"].connect(() => store.setValue(key, prefs[key]))
        }
    }
    background: Rectangle { color: "#20232c"; radius: 14; border.color: "#414450" }
    contentItem: ColumnLayout {
        spacing: menu.compact ? 2 : 5
        RowLayout {
            Text { text: "播放与导出"; color: "white"; font { pixelSize: 17; weight: Font.DemiBold } Layout.fillWidth: true }
            DeckButton {
                objectName: "openUpdates"
                text: "软件更新"; quiet: true
                onClicked: menu.openUpdates()
            }
            DeckButton {
                text: persistentData ? "数据目录" : "临时模式"
                quiet: true
                tip: persistentData ? dataDirectory : "数据目录不可写或已被占用，本次不保存进度和偏好"
                onClicked: if (persistentData) menu.openData()
            }
            DeckButton { objectName: "closePreferences"; glyph: "close"; quiet: true; tip: "关闭设置"; onClicked: menu.close() }
        }
        RowLayout {
            Layout.fillWidth: true
            Text { text: "默认保存目录"; font.pixelSize: 14; color: "#d6d9e2"; Layout.fillWidth: true }
            DeckButton {
                objectName: "resetDestination"
                text: "恢复默认"; quiet: true; enabled: menu.destination !== defaultClips
                tip: defaultClips; onClicked: menu.resetFolder()
            }
            DeckButton {
                objectName: "chooseDestination"
                text: "选择目录…"; glyph: "open"
                tip: "用于新片段、原片副本和截图"; onClicked: menu.pickFolder()
            }
        }
        Text {
            objectName: "currentDestination"
            text: menu.destination || "上次的目录不可用，请重新选择"
            textFormat: Text.PlainText; elide: Text.ElideMiddle; Layout.fillWidth: true
            color: menu.destination ? "#81e6cf" : "#ffb38a"; font.pixelSize: 13
            ToolTip.visible: !!menu.destination && locationHover.hovered
            ToolTip.text: menu.destination
            HoverHandler { id: locationHover }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: "#393c47" }
        component Option: RowLayout {
            id: line
            required property string label
            required property string key
            required property string off
            required property string on
            Layout.fillWidth: true
            Text { text: line.label; color: "#d6d9e2"; font.pixelSize: 14; Layout.fillWidth: true }
            Repeater {
                model: [line.off, line.on]
                DeckButton {
                    required property string modelData
                    required property int index
                    objectName: line.key + index
                    text: modelData
                    primary: prefs[line.key] === (index === 1)
                    Layout.preferredWidth: 107
                    Layout.preferredHeight: menu.compact ? 32 : 38
                    onClicked: prefs[line.key] = index === 1
                }
            }
        }
        Option { label: "画面操作"; key: "zones"; off: "单击播放"; on: "网页四区"; visible: !menu.advanced }
        Text {
            text: prefs.zones ? "左右换片，中左上下定位，中右微调 ±2 秒。\n中间右键截图，右侧右键播放或暂停。" : "单击画面播放或暂停，按 S 截图。"
            color: "#a5a9b7"; font.pixelSize: 13; lineHeight: 1.3; visible: !menu.advanced
        }
        Option { label: "截图   S"; key: "png"; off: "JPG"; on: "PNG"; visible: !menu.advanced }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: "#393c47"; visible: !menu.advanced }
        RowLayout {
            Layout.fillWidth: true
            Text { text: Qt.platform.os === "osx" ? "输出   G / ⌘E" : "输出   G / F5"; color: "#d6d9e2"; font.pixelSize: 14; Layout.fillWidth: true }
            Repeater {
                model: ["MP4", "MKV", "WebM"]
                DeckButton {
                    required property string modelData
                    required property int index
                    objectName: "output" + index
                    text: modelData; primary: prefs.output === index
                    Layout.preferredWidth: 80
                    onClicked: prefs.output = index
                }
            }
        }
        Option { label: "剪辑策略"; key: "automatic"; off: "手动确认"; on: "自动处理" }
        Option { label: "转码"; key: "hardware"; off: "软件 · 高质量"; on: "硬件优先"; visible: (Qt.platform.os === "osx" || menu.advanced) && prefs.output !== 2 }
        Text {
            Layout.fillWidth: true; wrapMode: Text.Wrap; visible: !menu.advanced
            text: (prefs.automatic ? "沿用播放音轨，长关键帧自动转码。" +
                       (prefs.sdr || prefs.output === 2 ? "HDR 转码映射为 SDR。" : "优先保留 HDR。") :
                   "多音轨、字幕或长关键帧会提示确认。") +
                  "\n" + (prefs.output === 2 ? "WebM 转码使用 VP9 和 Opus。" :
                           prefs.hardware ? (Qt.platform.os === "osx" ? "优先用 VideoToolbox，失败时回到软件。" : "依次试用 NVENC、QSV、AMF，失败时回退软件。") : "软件高质量转码，音频使用 AAC。") +
                  "F4 复制原文件。"
            color: "#a5a9b7"; font.pixelSize: 13; lineHeight: 1.3
        }
        DeckButton {
            objectName: "advanced"
            text: menu.advanced ? "收起高级设置" : "高级设置"
            quiet: true
            onClicked: menu.advanced = !menu.advanced
        }
        Option { label: "色彩"; key: "sdr"; off: "优先保留"; on: "兼容 SDR"; visible: menu.advanced }
        Option { label: "时间轴   Ctrl+Shift+B"; key: "filmstrip"; off: "简洁"; on: "胶片与波形"; visible: menu.advanced && Qt.platform.os === "windows" }
        Option { label: Qt.platform.os === "osx" ? "精剪   ⌘E" : "精剪   F5"; key: "smart"; off: "整段编码"; on: "智能剪辑"; visible: menu.advanced }
        Option { label: "最后尝试"; key: "rescue"; off: "严格输出"; on: "抢救片段"; visible: menu.advanced && prefs.automatic }
        Text {
            visible: menu.advanced
            Layout.fillWidth: true; wrapMode: Text.Wrap
            text: !prefs.automatic ? "手动模式保留所选音轨和格式，HDR 转 WebM 请选择兼容 SDR。" :
                  prefs.rescue ? "常规导出失败时，允许 MP4 改存 MKV、播放器解码或仅保存画面。结果会在任务中标明。" :
                                 "只保存指定格式。源文件有声音时，禁止无声输出。"
            color: "#a5a9b7"; font.pixelSize: 13; lineHeight: 1.3
        }
    }
}
