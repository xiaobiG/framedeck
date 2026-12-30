import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: panel
    required property Session session
    required property var player
    required property bool previews
    required property bool scanning
    required property string summary
    required property string error
    required property int directoryCount
    required property int temporaryCount
    readonly property bool temp: session.temporary
    readonly property bool mac: Qt.platform.os === "osx"
    readonly property bool compact: !mac && height < 270
    readonly property string accent: "#ff8972"
    color: mac ? "#121317" : "#171920"
    clip: true

    signal switchRequested(bool useTemp)
    signal selected(int n)
    signal removeRequested(int n)
    signal clearRequested()
    signal rescan()

    component ListTab: AbstractButton {
        id: tab
        required property bool tempTab
        required property int total
        readonly property bool activeTab: panel.temp === tempTab
        Layout.fillWidth: true
        Layout.preferredWidth: 110
        Layout.preferredHeight: 37
        focusPolicy: Qt.NoFocus
        hoverEnabled: true
        Accessible.name: text
        onClicked: panel.switchRequested(tempTab)
        background: Rectangle {
            radius: 7
            color: parent.activeTab ? "#343743" : parent.hovered ? "#242731" : "transparent"
        }
        contentItem: Item {
            Row {
                spacing: 8
                anchors.centerIn: parent
                Text {
                    text: tab.text
                    font.pixelSize: 14
                    font.weight: Font.DemiBold
                    color: tab.activeTab ? "#fafafe" : "#b3b7c6"
                    anchors.verticalCenter: parent.verticalCenter
                }
                Text {
                    color: tab.activeTab ? panel.accent : "#8e95a7"
                    text: tab.total
                    font { family: panel.mac ? "Menlo" : "Consolas"; pixelSize: 13 }
                    anchors.verticalCenter: parent.verticalCenter
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        Rectangle {
            color: "#101218"
            radius: 9
            Layout.fillWidth: true
            Layout.preferredHeight: 45
            Layout.margins: panel.compact ? 6 : 13
            RowLayout {
                anchors.fill: parent
                anchors.margins: 4
                spacing: 4
                ListTab { objectName: "directoryTab"; text: "目录"; tempTab: false; total: panel.directoryCount }
                ListTab { objectName: "tempTab"; text: "临时"; tempTab: true; total: panel.temporaryCount }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 19; Layout.rightMargin: 9
            Layout.preferredHeight: 40
            Layout.bottomMargin: panel.compact ? 0 : 8
            spacing: 7
            Glyph { kind: temp ? "play" : "open"; ink: "#a4abbd"; implicitWidth: 17 }
            Text {
                text: panel.temp ? "关闭应用后清空" :
                      panel.mac && panel.session.directory ? panel.session.directory.split("/").pop() || "/" :
                      panel.session.directory || "未选择目录"
                textFormat: Text.PlainText
                Layout.fillWidth: true; elide: Text.ElideMiddle
                color: "#b4bac9"; font.pixelSize: 12
                ToolTip.visible: pathHover.hovered && (truncated || (panel.mac && !panel.temp && !!panel.session.directory))
                ToolTip.text: panel.temp ? text : panel.session.directory
                HoverHandler { id: pathHover }
            }
            DeckButton {
                objectName: "refreshButton"
                visible: !panel.temp && !!panel.session.directory
                glyph: "refresh"; quiet: true; tip: "重新扫描当前目录"
                onClicked: panel.rescan()
            }
            DeckButton {
                objectName: "clearTemporary"
                visible: panel.temp && panel.temporaryCount > 0
                text: "清空"; quiet: true; tip: "清空临时列表，保留磁盘文件"
                onClicked: panel.clearRequested()
            }
        }
        Rectangle { color: "#292c36"; Layout.fillWidth: true; Layout.preferredHeight: 1 }
        Item {
            Layout.fillHeight: true; Layout.fillWidth: true
            Column {
                anchors.centerIn: parent
                spacing: 13
                visible: !panel.session.count
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    color: "#a7adbe"
                    font.pixelSize: 13
                    text: panel.temp ? "临时列表为空" : panel.scanning ? "正在扫描…" :
                        panel.error ? "目录不可用，请重新选择" :
                        panel.session.directory ? "未找到视频" : "这里将显示目录中的视频"
                }
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    visible: !panel.scanning || panel.temp
                    color: "#898fa0"
                    font.pixelSize: 12
                    text: panel.temp ? (panel.mac ? "⌘O   添加视频" : "Ctrl + O   添加视频")
                                     : (panel.mac ? "⇧⌘O   打开目录" : "Ctrl + Shift + O   打开目录")
                }
            }
            ListView {
                id: view
                objectName: "entries"
                anchors { fill: parent; topMargin: panel.compact ? 3 : 8; bottomMargin: panel.compact ? 3 : 8 }
                model: panel.session.entries
                currentIndex: panel.session.selected
                clip: true; reuseItems: true
                spacing: 4
                keyNavigationEnabled: false
                boundsBehavior: Flickable.StopAtBounds
                highlightMoveDuration: 0
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                delegate: Item {
                    id: row
                    required property int index
                    required property string filename
                    required property string path
                    required property string detail
                    readonly property bool chosen: index === panel.session.selected
                    width: ListView.view.width; height: panel.previews ? (panel.height < 340 ? 59 : 70) : 60
                    property bool pooled: false
                    ListView.onPooled: pooled = true
                    ListView.onReused: pooled = false
                    Rectangle {
                        anchors { fill: parent; leftMargin: 9; rightMargin: 9 }
                        radius: 8
                        color: row.chosen ? (panel.mac ? "#322426" : "#392a2d") : hover.hovered ? "#242731" : "transparent"
                        border.width: panel.mac && row.chosen ? 1 : 0
                        border.color: "#663d38"
                        HoverHandler { id: hover }
                        MouseArea {
                            anchors.fill: parent
                            onClicked: panel.selected(row.index)
                        }
                        ToolTip.visible: hover.hovered && !remove.hovered
                        ToolTip.delay: 800
                        ToolTip.text: row.path
                        RowLayout {
                            anchors { fill: parent; leftMargin: 9; rightMargin: 6 }
                            spacing: 8
                            Item {
                                visible: !panel.previews
                                Layout.preferredWidth: 29; Layout.fillHeight: true
                                Glyph { anchors.centerIn: parent; kind: "play"; ink: panel.accent; visible: row.chosen; width: 16 }
                                Text {
                                    anchors.centerIn: parent; visible: !row.chosen
                                    text: row.index + 1; color: "#969cab"
                                    font { family: panel.mac ? "Menlo" : "Consolas"; pixelSize: 12 }
                                }
                            }
                            Rectangle {
                                visible: panel.previews
                                Layout.preferredWidth: panel.width < 270 ? 68 : 82
                                Layout.preferredHeight: width * 9 / 16
                                color: "#22242b"; radius: 4
                                Glyph { anchors.centerIn: parent; kind: "play"; width: 15; ink: "#949aa8" }
                                Image {
                                    anchors.fill: parent
                                    fillMode: Image.PreserveAspectCrop; clip: true; cache: false
                                    source: visible && !row.pooled && row.path ?
                                        "image://preview/cover/0/0/" + panel.player.previewKey(row.path) : ""
                                }
                                Rectangle {
                                    anchors { left: parent.left; bottom: parent.bottom; margins: 3 }
                                    width: Math.max(18, number.implicitWidth + 6); height: 15; radius: 3
                                    color: row.chosen ? panel.accent : "#c00a0a10"
                                    Text {
                                        id: number
                                        visible: !row.chosen; anchors.centerIn: parent
                                        text: row.index + 1; font { family: panel.mac ? "Menlo" : "Consolas"; pixelSize: 10 }
                                        color: "white"
                                    }
                                    Glyph { visible: row.chosen; anchors.centerIn: parent; kind: "play"; ink: "#231912"; width: 11 }
                                }
                            }
                            ColumnLayout {
                                Layout.fillWidth: true; spacing: 3
                                Text {
                                    text: row.path === demoClip ? "暮光航线" : row.filename; textFormat: Text.PlainText
                                    color: row.chosen ? panel.accent : "#eceef5"
                                    Layout.fillWidth: true; elide: Text.ElideMiddle
                                    font { pixelSize: 14; weight: Font.Medium }
                                }
                                Text {
                                    text: row.path === demoClip ? "内置试剪样片" : row.detail; textFormat: Text.PlainText
                                    color: "#a0a7b9"; font.pixelSize: 12
                                    Layout.fillWidth: true; elide: Text.ElideLeft
                                }
                            }
                            DeckButton {
                                id: remove
                                visible: panel.temp; glyph: "close"; quiet: true
                                implicitWidth: 30; implicitHeight: 30
                                tip: "仅移出列表"
                                onClicked: panel.removeRequested(row.index)
                            }
                        }
                    }
                }
            }
        }
        Rectangle { color: "#292c36"; Layout.fillWidth: true; Layout.preferredHeight: 1 }
        Text {
            visible: !panel.compact || !!panel.error
            Layout.fillWidth: true
            Layout.margins: 15; font.pixelSize: 12
            color: "#a3abbd"; elide: Text.ElideRight
            text: panel.temp ? "移出列表不会删除磁盘文件" :
                panel.scanning ? "正在扫描  ·  已找到 " + panel.directoryCount + " 条" :
                panel.error || (panel.session.directory ?
                    "共 " + panel.directoryCount + " 条视频" + (panel.summary ? "    ·    " + panel.summary : "") :
                    "自动记住上次播放位置")
        }
    }
    Rectangle { anchors.right: parent.right; height: parent.height; width: 1; color: "#2c2f38" }
}
