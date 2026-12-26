import QtQuick
import QtQuick.Controls

AbstractButton {
    id: control
    property string glyph
    property string tip
    property bool primary: false
    property bool quiet: false
    property string keyHint
    implicitWidth: Math.max(38, content.implicitWidth + (text ? 28 : 16))
    implicitHeight: 38
    focusPolicy: Qt.NoFocus
    hoverEnabled: true
    opacity: enabled ? 1 : 0.4
    Accessible.name: text || tip
    ToolTip.text: tip
    ToolTip.visible: hovered && tip.length > 0
    ToolTip.delay: 450
    background: Rectangle {
        radius: 9
        color: control.primary ? (control.down ? "#f36651" : control.hovered ? "#ff9a80" : "#ff8269")
             : control.down ? "#34373f" : control.hovered ? "#2e323c" : control.quiet ? "transparent" : "#23262f"
        border.width: control.quiet || control.primary ? 0 : 1
        border.color: "#373b46"
    }
    contentItem: Item {
        Row {
            id: content
            anchors.centerIn: parent
            spacing: 8
            Glyph {
                visible: !!control.glyph
                kind: control.glyph
                ink: control.primary ? "#231912" : "#e0e3eb"
                anchors.verticalCenter: parent.verticalCenter
            }
            Text {
                visible: !!control.text
                text: control.text
                anchors.verticalCenter: parent.verticalCenter
                color: control.primary ? "#231912" : "#f1f2f7"
                font.pixelSize: 14
                font.weight: Font.DemiBold
            }
            Rectangle {
                visible: !!control.keyHint
                width: 19; height: 20; radius: 4
                color: control.primary ? "#23000000" : "#18ffffff"
                anchors.verticalCenter: parent.verticalCenter
                Text {
                    text: control.keyHint
                    color: control.primary ? "#36221a" : "#dcdfe6"
                    font.pixelSize: 12
                    font.bold: true
                    anchors.centerIn: parent
                }
            }
        }
    }
}
