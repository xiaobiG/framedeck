import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtCore

Popup {
    id: menu
    focus: true
    modal: true
    dim: false
    width: 416
    padding: 16
    property alias options: prefs
    signal openData()
    QtObject {
        id: prefs
        property bool zones: true
        property bool introduced: false
        property bool png: false
        property bool sdr: false
        property bool hardware: false
        property bool smart: true
        property int output: 0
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
        for (const key of ["zones", "introduced", "png", "sdr", "hardware", "smart", "output", "dockX", "dockY"]) {
            const value = store.value(key, prefs[key])
            if (typeof prefs[key] === "boolean") prefs[key] = value === true || value === "true"
            else if (key === "output") prefs.output = [0, 1, 2].includes(Number(value)) ? Number(value) : 0
            else if (isFinite(Number(value))) prefs[key] = Number(value)
            prefs[key + "Changed"].connect(() => store.setValue(key, prefs[key]))
        }
    }
    background: Rectangle { color: "#20232c"; radius: 14; border.color: "#414450" }
    contentItem: ColumnLayout {
        spacing: 7
        RowLayout {
            Text { text: "画面与导出"; color: "white"; font { pixelSize: 17; weight: Font.DemiBold } Layout.fillWidth: true }
            DeckButton {
                text: persistentData ? "数据目录" : "临时模式"
                quiet: true
                tip: persistentData ? dataDirectory : "数据目录不可写或已被占用，本次不保存进度和偏好"
                onClicked: if (persistentData) menu.openData()
            }
            DeckButton { glyph: "close"; quiet: true; onClicked: menu.close() }
        }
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
                    onClicked: prefs[line.key] = index === 1
                }
            }
        }
        Option { label: "画面操作"; key: "zones"; off: "单击播放"; on: "网页四区" }
        Text {
            text: prefs.zones ? "左右换片，中左上下定位，中右微调 ±2 秒。\n中间右键截图，右侧右键播放或暂停。" : "单击画面播放或暂停，按 S 截图。"
            color: "#a5a9b7"; font.pixelSize: 13; lineHeight: 1.3
        }
        Option { label: "截图   S"; key: "png"; off: "JPG"; on: "PNG" }
        Text { text: "同时复制 PNG。HDR 截图映射为 SDR。"; color: "#a5a9b7"; font.pixelSize: 13 }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: "#393c47" }
        RowLayout {
            Layout.fillWidth: true
            Text { text: "输出   G / F5"; color: "#d6d9e2"; font.pixelSize: 14; Layout.fillWidth: true }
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
        Option { label: "色彩"; key: "sdr"; off: "保留原色彩"; on: "兼容 SDR" }
        Option { label: "精剪   F5"; key: "smart"; off: "整段编码"; on: "智能剪辑" }
        Option { label: "转码"; key: "hardware"; off: "软件 · 高质量"; on: "硬件优先"; visible: prefs.output !== 2 }
        Text {
            Layout.fillWidth: true; wrapMode: Text.Wrap
            text: (prefs.output === 2 ? "WebM 转码使用 VP9 和 Opus，耗时较长。" :
                  (prefs.sdr ? "转码使用 H.264 和 AAC。" : "转码使用 H.264 或 H.265 和 AAC。")) +
                  (prefs.sdr ? "HDR 映射到 BT.709。" : prefs.output === 2 ? "HDR 转码请选兼容 SDR。" : "保留支持的 HDR。") +
                  "\nG 优先直拷，F4 始终复制原文件。"
            color: "#a5a9b7"; font.pixelSize: 13; lineHeight: 1.3
        }
    }
}
