import QtQuick

Canvas {
    id: icon
    property string kind
    property color ink: "#f1f3f6"
    implicitWidth: 20
    implicitHeight: width
    onKindChanged: requestPaint()
    onInkChanged: requestPaint()
    onPaint: {
        const ctx = getContext("2d")
        ctx.reset()
        ctx.scale(width / 24, height / 24)
        ctx.strokeStyle = ink
        ctx.fillStyle = ink
        ctx.lineWidth = 1.8
        ctx.lineJoin = "round"
        ctx.lineCap = "round"
        function line(p, fill) {
            ctx.beginPath()
            ctx.moveTo(p[0], p[1])
            for (let i = 2; i < p.length; i += 2) ctx.lineTo(p[i], p[i+1])
            if (fill) ctx.fill()
            else ctx.stroke()
        }
        switch (kind) {
        case "stepBack":
        case "stepNext":
            if (kind === "stepBack") {
                ctx.translate(24,0)
                ctx.scale(-1,1)
            }
            line([4,5,15,12,4,19,4,5])
            line([19,5,19,19])
            break
        case "speaker":
        case "muted":
            line([2,9,6,9,11,4,11,20,6,15,2,15,2,9])
            if (kind === "muted") {
                line([15,9,21,15])
                line([15,15,21,9])
            } else {
                for (const r of [5,9]) {
                    ctx.beginPath()
                    ctx.arc(12,12,r,-0.8,0.8)
                    ctx.stroke()
                }
            }
            break
        case "copy":
            ctx.strokeRect(8,8,12,13)
            line([15,5,15,3,3,3,3,15,5,15])
            break
        case "tasks":
            for (const y of [5,12,19]) {
                line([8,y,21,y])
                ctx.fillRect(2,y-1.3,2.6,2.6)
            }
            break
        case "panel":
            ctx.strokeRect(3,4,18,16)
            line([10,4,10,20])
            break
        case "refresh":
            ctx.beginPath()
            ctx.arc(12,12,8,0.2,Math.PI*1.8)
            ctx.stroke()
            line([19,3,19,8,14,8])
            break
        case "close":
            line([6,6,18,18])
            line([18,6,6,18])
            break
        case "repeat":
            line([3,11,3,8,5,6,19,6]); line([16,3,20,6,16,9])
            line([21,13,21,16,19,18,5,18]); line([8,15,4,18,8,21])
            break
        case "brand":
            line([3,3,11,3,16,8,10,8,8,6,6,6,6,18,8,18,10,16,16,16,11,21,3,21],true)
            line([11,9,19,9,22,12,19,15,11,15,14,12],true)
            break
        case "open":
            line([2,19,2,5,9,5,11,8,20,8,20,10])
            line([2,19,5,10,22,10,19,19,2,19])
            break
        case "play": line([6,3,21,12,6,21], true); break
        case "pause":
            ctx.fillRect(5,4,5,16)
            ctx.fillRect(14,4,5,16)
            break
        case "back":
        case "next":
            if (kind === "back") {
                ctx.translate(24,0)
                ctx.scale(-1,1)
            }
            line([4,5,16,12,4,19],true)
            ctx.fillRect(17,5,2,14)
            break
        case "cut":
            for (const y of [6,18]) {
                ctx.beginPath()
                ctx.arc(6,y,3,0,2*Math.PI)
                ctx.stroke()
            }
            line([8,8,21,20])
            line([8,16,21,4])
            break
        case "expand":
            line([3,9,3,4,9,4]); line([15,4,21,4,21,9])
            line([3,15,3,20,9,20]); line([15,20,21,20,21,15])
            break
        case "shrink":
            line([3,9,9,9,9,3]); line([15,3,15,9,21,9])
            line([3,15,9,15,9,21]); line([15,21,15,15,21,15])
            break
        case "add": line([12,4,12,20]); line([4,12,20,12]); break
        case "check": line([4,12,9,17,20,6]); break
        }
    }
}
