import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

Popup {
    id: panel
    required property var service
    required property bool busy
    readonly property bool signed: !!service && service.signedUpdates
    readonly property bool waiting: signed && busy
    readonly property bool windows: Qt.platform.os === "windows"
    FileDialog {
        id: archive
        title: "选择从发布页下载的 Windows 绿色包"
        nameFilters: ["Windows 绿色包 (*.zip)"]
        onAccepted: panel.service.verify(selectedFile)
    }
    width: 444
    focus: true
    modal: true
    padding: 20
    function check() {
        if (!service || waiting) return
        if (signed) close()
        service.check()
    }
    background: Rectangle { color: "#20232c"; radius: 16; border.color: "#424551" }
    component UpdateSwitch: Switch {
        id: control
        padding: 5
        implicitWidth: 56
        implicitHeight: 38
        indicator: Rectangle {
            x: 5; y: 6; width: 46; height: 26; radius: 13
            color: control.checked ? "#79e4cd" : "#494e5c"
            opacity: control.enabled ? 1 : 0.45
            border.color: control.visualFocus ? "white" : color
            Rectangle {
                x: 3 + control.visualPosition * 20; y: 3
                width: 20; height: 20; radius: 10
                color: control.checked ? "#153531" : "#fafafa"
                Behavior on x { enabled: !control.pressed; NumberAnimation { duration: 100 } }
            }
        }
    }
    contentItem: ColumnLayout {
        spacing: 14
        RowLayout {
            Layout.fillWidth: true
            ColumnLayout {
                spacing: 4
                Text { text: "软件更新"; color: "white"; font { pixelSize: 20; weight: Font.DemiBold } }
                Text {
                    text: "FrameDeck  " + (panel.service?.version ?? "") + (panel.windows ? "    ·    Windows x64" : "    ·    Apple Silicon")
                    color: "#acb3c2"; font.pixelSize: 13
                }
            }
            Item { Layout.fillWidth: true }
            DeckButton { objectName: "closeUpdates"; glyph: "close"; quiet: true; tip: "关闭"; onClicked: panel.close() }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: "#393c47" }
        RowLayout {
            Text { text: "每天自动检查"; color: "#e4e7ef"; font.pixelSize: 15; Layout.fillWidth: true }
            UpdateSwitch {
                objectName: "autoUpdates"
                Accessible.name: "每天自动检查"
                checked: !!panel.service?.automatic
                enabled: persistentData
                onToggled: panel.service.automatic = checked
            }
        }
        RowLayout {
            visible: panel.signed
            Text { text: "自动下载并安装更新"; color: "#e4e7ef"; font.pixelSize: 15; Layout.fillWidth: true }
            UpdateSwitch {
                Accessible.name: "自动下载并安装更新"
                checked: !!panel.service?.downloads
                enabled: !!panel.service?.automatic
                onToggled: panel.service.downloads = checked
            }
        }
        Text {
            Layout.fillWidth: true; wrapMode: Text.Wrap; lineHeight: 1.35
            color: "#acb3c2"; font.pixelSize: 13
            text: panel.windows ? "检查 GitHub 上的 Windows 绿色版（含预发布）。仅提醒，需手动下载。校验只读取本地 ZIP，不上传文件。"
                  : panel.signed ? "从 GitHub 获取更新，安装前会校验更新清单和安装包的签名。"
                               : "发现新版时会提醒你前往 GitHub 手动下载安装。\n检查时不会上传视频或播放记录。"
        }
        Text {
            objectName: "updateStatus"
            Layout.fillWidth: true; wrapMode: Text.Wrap; visible: !!text
            text: panel.waiting ? "文件任务完成后即可更新。" : (panel.service?.status ?? "")
            textFormat: Text.PlainText; color: "#8de5d0"; font.pixelSize: 14
        }
        RowLayout {
            Layout.fillWidth: true
            DeckButton { text: "发布页 ↗"; quiet: true; onClicked: panel.service.openReleases() }
            DeckButton {
                text: "校验 ZIP"; visible: panel.windows && !!panel.service?.canVerify
                enabled: !panel.service?.checking
                onClicked: archive.open()
            }
            Item { Layout.fillWidth: true }
            DeckButton {
                objectName: "checkForUpdates"; primary: true
                enabled: !!panel.service && !panel.service.checking && !panel.waiting
                text: panel.service?.checking ? "处理中…" : "检查更新"
                onClicked: panel.check()
            }
        }
    }
}
