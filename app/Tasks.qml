import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: panel
    required property var queue
    required property var rows
    signal dismiss()
    signal locate(string path)
    signal retarget(int taskId)
    color: "#1a1c24"
    border.color: "#393c47"
    radius: 13
    clip: true
    // Absorb clicks on the drawer itself so the video beneath it stays playing.
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; hoverEnabled: true }
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 16
        spacing: 13
        RowLayout {
            Layout.fillWidth: true
            spacing: 9
            Glyph { kind: "tasks"; ink: "#ff8a73" }
            Text { text: "文件任务"; color: "#fafafa"; font { pixelSize: 17; weight: Font.DemiBold } }
            Text {
                color: "#acb1c2"; font.pixelSize: 12
                text: panel.queue.pending ? panel.queue.pending + " 项未完成" : ""
                Layout.fillWidth: true
            }
            DeckButton {
                objectName: "clearTasks"
                text: "清理记录"; quiet: true
                enabled: panel.rows.count > 0
                tip: "仅清理已完成、已取消和失败的记录，保留磁盘文件"
                onClicked: panel.queue.clear_finished()
            }
            DeckButton { glyph: "close"; quiet: true; tip: "收起任务   T"; onClicked: panel.dismiss() }
        }
        Rectangle { color: "#323541"; Layout.fillWidth: true; Layout.preferredHeight: 1 }
        ListView {
            id: list
            objectName: "taskList"
            Layout.fillWidth: true; Layout.fillHeight: true
            model: panel.rows
            clip: true
            spacing: 10
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            Text {
                visible: list.count === 0
                anchors.centerIn: parent
                color: "#acb1c2"; font.pixelSize: 14
                text: "按 G 保存片段，按 F4 复制原文件"
            }
            delegate: Rectangle {
                id: card
                required property string payload
                readonly property var job: JSON.parse(payload)
                property bool details: false
                readonly property string ink: job.failed ? "#ff9887" : job.done ? "#7cd3b5" :
                    job.decision || job.interrupted ? "#ffc782" : "#b9bfd0"
                width: ListView.view.width - 8
                implicitHeight: content.implicitHeight + 28
                radius: 9
                color: "#222530"
                border.color: job.decision ? "#91664d" : "#303441"
                ColumnLayout {
                    id: content
                    anchors { left: parent.left; right: parent.right; top: parent.top; margins: 14 }
                    spacing: 9
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Glyph { kind: card.job.copying ? "copy" : "cut"; ink: "#acb1c2"; implicitWidth: 17 }
                        Text {
                            Layout.fillWidth: true
                            text: card.job.name; textFormat: Text.PlainText
                            color: "#f5f6f8"; elide: Text.ElideMiddle
                            font { pixelSize: 15; weight: Font.DemiBold }
                        }
                        Text {
                            color: card.ink
                            font { pixelSize: 13; weight: Font.DemiBold }
                            text: card.job.status + (card.job.working && card.job.pct ? "   " + card.job.pct + "%" : "")
                        }
                    }
                    Text {
                        Layout.fillWidth: true; color: "#afb5c6"; font.pixelSize: 12
                        textFormat: Text.PlainText; elide: Text.ElideMiddle
                        text: card.job.operation + "   ·   " + (card.job.copying ? card.job.size + "   ·   " : "") +
                            (card.job.output || card.job.folder)
                    }
                    Rectangle {
                        visible: card.job.working
                        radius: 2; color: "#424655"; Layout.fillWidth: true; Layout.preferredHeight: 4
                        Rectangle { height: parent.height; radius: 2; width: parent.width * card.job.pct / 100; color: "#ff896f" }
                    }
                    Text {
                        visible: !!card.job.request && (card.details || card.job.decision || !card.job.actual)
                        text: "请求    " + card.job.request
                        color: "#c1c6d5"; font.pixelSize: 12
                    }
                    Text {
                        visible: !!card.job.actual
                        text: (card.job.done ? "实际" : card.job.decision ? "对齐" : "预计") + "    " + card.job.actual
                        color: card.job.decision ? card.ink : "#e3e6ef"; font.pixelSize: 12
                    }
                    Text {
                        objectName: "jobMethod_" + card.job.taskId
                        Layout.fillWidth: true; visible: !!card.job.method
                        text: card.details ? card.job.method : card.job.method.split("\n")[0]; wrapMode: Text.Wrap; textFormat: Text.PlainText
                        color: "#8ae5d7"; font.pixelSize: 12
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: !!card.job.notice && card.job.done
                        text: card.job.notice; color: "#ffc486"; font.pixelSize: 13
                        wrapMode: Text.Wrap; textFormat: Text.PlainText
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: !!card.job.problem
                        text: card.job.problem
                        wrapMode: Text.Wrap; textFormat: Text.PlainText
                        font.pixelSize: 13; color: card.ink
                    }
                    Text {
                        visible: card.job.decision
                        Layout.fillWidth: true
                        font.pixelSize: 12; color: "#c6cad5"; wrapMode: Text.Wrap
                        text: card.job.canEncode ? "重编码仅处理所选短片，画质可能略有变化。" :
                            "该素材不支持短片重编码，可保留原编码或取消。"
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        DeckButton {
                            objectName: "short_" + card.job.taskId
                            visible: card.job.canEncode; primary: true
                            text: "重编码 " + card.job.shortSeconds + " 秒"
                            tip: "按提交时选择的格式，仅重编码请求区间"
                            onClicked: panel.queue.choose(card.job.taskId, true)
                        }
                        DeckButton {
                            objectName: "long_" + card.job.taskId
                            visible: card.job.canExtend
                            text: "原编码 " + card.job.longSeconds + " 秒"
                            tip: "按关键帧向外对齐，保留原编码"
                            onClicked: panel.queue.choose(card.job.taskId, false)
                        }
                        DeckButton {
                            visible: card.job.done; glyph: "open"; text: "打开所在目录"
                            onClicked: panel.locate(card.job.output)
                        }
                        DeckButton {
                            objectName: "retry_" + card.job.taskId
                            visible: card.job.retryable; text: "重试"; glyph: "refresh"
                            tip: "使用原任务的保存目录重试"
                            onClicked: panel.queue.retry(card.job.taskId, "")
                        }
                        DeckButton {
                            visible: card.job.retryable; text: "换目录重试"
                            onClicked: panel.retarget(card.job.taskId)
                        }
                        Item { Layout.fillWidth: true }
                        DeckButton {
                            visible: !card.job.decision
                            quiet: true; text: card.details ? "收起" : "详情"
                            onClicked: card.details = !card.details
                        }
                        DeckButton {
                            objectName: "cancel_" + card.job.taskId
                            visible: card.job.cancelable; quiet: true
                            text: card.job.interrupted ? "忽略" : "取消"
                            onClicked: panel.queue.cancel(card.job.taskId)
                        }
                    }
                    Text {
                        visible: card.details
                        color: "#a7b0c3"; font.pixelSize: 12; lineHeight: 1.3
                        textFormat: Text.PlainText; wrapMode: Text.WrapAnywhere
                        Layout.fillWidth: true
                        text: "来源  " + card.job.source + "\n保存  " + (card.job.output || card.job.folder) +
                              (card.job.detail ? "\n" + card.job.detail : "")
                    }
                }
            }
        }
    }
    function reveal(index) {
        Qt.callLater(function() { if (index >= 0 && index < list.count) list.positionViewAtIndex(index, ListView.Beginning) })
    }
}
