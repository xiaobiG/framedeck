// Build-time artwork. Generate the Dock icon from the original FrameDeck
// mark, and a practice clip with a matching installer background.
#include <QCoreApplication>
#include <QGuiApplication>
#include <QDir>
#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <random>
#ifdef Q_OS_WIN
#include <fcntl.h>
#include <io.h>
#endif

namespace {
QColor mix(const QColor &a, const QColor &b, double t) {
    t = std::clamp(t, 0., 1.);
    return QColor::fromRgbF(a.redF()*(1-t) + b.redF()*t, a.greenF()*(1-t) + b.greenF()*t,
                             a.blueF()*(1-t) + b.blueF()*t);
}
QImage icon(int size) {
    QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    p.scale(size / 1024., size / 1024.);
    QLinearGradient slate(90, 60, 900, 940);
    slate.setColorAt(0, QColor("#414657"));
    slate.setColorAt(.52, QColor("#20222e"));
    slate.setColorAt(1, QColor("#0d1019"));
    p.setBrush(slate);
    p.setPen(QPen(QColor("#565c6d"), 6));
    p.drawRoundedRect(QRectF(94, 94, 836, 836), 188, 188);
    p.translate(512, 512);
    p.scale(30, 30);
    p.translate(-12.5, -12);
    p.setPen(Qt::NoPen);
    QLinearGradient coral(3, 3, 17, 21);
    coral.setColorAt(0, QColor("#ffd3ab"));
    coral.setColorAt(.42, QColor("#ff886c"));
    coral.setColorAt(1, QColor("#f64d44"));
    p.setBrush(coral);
    p.drawPolygon(QPolygonF{{3,3},{11,3},{16,8},{10,8},{8,6},{6,6},{6,18},{8,18},{10,16},{16,16},{11,21},{3,21}});
    p.setBrush(QColor("#ffad87"));
    p.drawPolygon(QPolygonF{{11,9},{19,9},{22,12},{19,15},{11,15},{14,12}});
    return image;
}

double noise(int i) {
    unsigned x = unsigned(i) * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    return double((x >> 22u) ^ x) / 2147483648. - 1.;
}
double ridge(double x) {
    double sum = 0, amp = 1;
    for (int i = 0; i < 9; ++i, x *= 2.03, amp *= .54) {
        const int n = int(std::floor(x));
        sum += std::lerp(noise(n), noise(n+1), x-n) * amp;
    }
    return sum;
}

QImage evening(double t) {
    constexpr int w = 1600, h = 900, water = 564;
    constexpr double pi = 3.14159265;
    QImage image(w, h, QImage::Format_RGB32);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    p.setPen(Qt::NoPen);
    const double dusk = std::sin(t*pi);
    const double night = std::clamp(2*t-1, 0., 1.);
    const double sun = 1100 - 190*t;
    const double elevation = 187 + 434*t;
    const auto top = mix(mix("#255485", "#482c66", dusk), "#070f32", night);
    const auto mid = mix(mix("#87cecd", "#ff7170", dusk), "#48469b", night);
    const auto horizon = mix(mix("#fff5bc", "#ffbe76", dusk), "#d689b5", night);
    QLinearGradient sky(0, -15, 0, water);
    sky.setColorAt(0, top); sky.setColorAt(.69, mid); sky.setColorAt(1, horizon);
    p.fillRect(image.rect(), sky);
    std::mt19937 gen(127);
    for (int i=0; i<820; ++i) {
        double x = gen()%w, y = gen()%500;
        const auto opacity = int((.12+.88*night)*(1-y/500)*(.75+.25*std::sin(i+31*t))*255);
        p.setBrush(QColor(233,245,255,opacity));
        double r = i%12 ? .9 : 2.2;
        p.drawEllipse(QPointF(x-t*18,y),r,r);
    }
    QRadialGradient glow(sun,elevation,550);
    glow.setColorAt(0,QColor(255,236,155,240)); glow.setColorAt(.35,QColor(255,164,86,98));
    glow.setColorAt(1,QColor(255,143,80,0));
    p.setOpacity(1-night);
    p.fillRect(image.rect(), glow);
    p.setBrush(QColor("#fff5cb"));
    p.drawEllipse(QPointF(sun,elevation), 102., 102.);
    p.setOpacity(night);
    p.setBrush(QColor("#ffe9da"));
    p.drawEllipse(QPointF(540, 250-104*night), 44., 44.);
    p.setOpacity(1);
    // Wind-sheared bands, moving a little faster than the far shore.
    for (int i=0; i<24; ++i) {
        const auto x = gen()%2200 - 390. + t*(84+i*3);
        const auto y = 80. + gen()%370;
        const auto length = 90. + gen()%490;
        QPolygonF cloud;
        for (int j=0; j<=50; ++j) {
            const double f = j/50.;
            cloud << QPointF(x+length*f, y-std::sin(pi*f)*(8+ridge(i*271+f*5)*5));
        }
        p.setBrush(QColor(255,230,196,int((25+i%5*9)*(1-night*.7))));
        p.drawPolygon(cloud);
    }
    const auto deep = mix("#14334f","#170f31",dusk);
    for (int k=0; k<6; ++k) {
        const auto base = mix(horizon,deep,.23+k*.142);
        QLinearGradient mist(0, 257+k*31, 0, water);
        mist.setColorAt(0, mix(base, top, .22)); mist.setColorAt(1, mix(base, horizon, .30-k*.05));
        p.setBrush(mist);
        QPolygonF line;
        line << QPointF(0,water);
        for (int x=0; x<=w; ++x) {
            const auto q = (x + 13*t*(k+1)*(k+1))/235. + 94*k;
            const auto d = std::abs((x - 900 + std::sin(k*3.4)*230)/900.);
            double y = 415 + k*33 - d*(119+k*32) + ridge(q)*67;
            if (k>=4) y += (1.+noise(x+int(t*60)))*3;
            line << QPointF(x,y);
        }
        line << QPointF(w,water);
        p.drawPolygon(line);
    }
    p.end();
    // Reflect only the sky and mountains. The apparent wavelength grows
    // towards the camera, and the sun path breaks up into moving glints.
    for (int y=water; y<h; ++y) {
        const double d = (y-water)/double(h-water);
        auto *dst = reinterpret_cast<QRgb *>(image.scanLine(y));
        const double a = y*1.73 + 14*t;
        const double bend = (std::sin(a)+std::sin(2.6*a))*3*d;
        for (int x=0; x<w; ++x) {
            const double wave = std::sin(x*.07+3*a) + std::sin(x*.013 + y*1.18 + 22*t);
            const int sample = std::clamp(int(2*water-y-1 + bend + (2+d*12)*wave),0,water-1);
            auto src = reinterpret_cast<const QRgb *>(image.constScanLine(sample))[x];
            const double distance = std::abs(x-sun)/(18+d*138);
            const double light = std::max(0.,(wave+.75-distance)*.37)*(1-night);
            const double shade = .92-.33*d;
            dst[x] = qRgb(std::min(255,int(qRed(src)*shade+light*195)),
                          std::min(255,int(qGreen(src)*shade+light*137+6)),
                          std::min(255,int(qBlue(src)*shade+light*65+21)));
        }
    }
    p.begin(&image);
    p.setRenderHint(QPainter::Antialiasing);
    p.setPen(Qt::NoPen);
    p.save();
    p.translate(213+t*707, 684+std::sin(t*18)*2);
    p.rotate(std::sin(t*24)*1.5);
    p.setBrush(QColor(10,18,33,100));
    p.drawEllipse(QPointF(0,7), 88., 3.);
    p.setBrush(QColor("#192033"));
    p.drawPolygon(QPolygonF{{-64,-14},{78,-17},{42,1},{-43,1}});
    p.fillRect(-3,-140,3,130,QColor("#192033"));
    p.setBrush(mix("#fff1c8","#8f8ab0",night));
    QPainterPath sail;
    sail.moveTo(2,-139); sail.quadTo(57,-51,63,-25); sail.lineTo(2,-25); sail.closeSubpath();
    p.drawPath(sail);
    p.setBrush(mix("#ff694c","#b84364",night));
    p.drawPolygon(QPolygonF{{-7,-124},{-7,-26},{-53,-21}});
    p.restore();
    for (int i=0; i<9; ++i) {
        p.save();
        p.translate(1400.-t*1280+i*38, 195+i*7+std::sin(i*2.3)*39+34*std::sin(t*8));
        p.setPen(QPen(QColor("#262030"),2.2,Qt::SolidLine,Qt::RoundCap));
        p.setBrush(Qt::NoBrush);
        const double flap = std::sin(i*2.2+t*102)*6;
        QPainterPath bird;
        bird.moveTo(-14,flap); bird.quadTo(-7,flap-4,0,2); bird.quadTo(7,flap-4,14,flap);
        p.drawPath(bird);
        p.restore();
    }
    QRadialGradient shade(800,445,930);
    shade.setColorAt(.42,QColor(10,6,42,0)); shade.setColorAt(1,QColor(10,6,42,96));
    p.fillRect(image.rect(),shade);
    return image;
}
}

// Finder draws the two draggable icons and their localized filenames.
static bool installer(const QString &folder, const QString &version) {
    const auto background = evening(.42);
    for (int scale : {1, 2}) {
        QImage image(660*scale, 420*scale, QImage::Format_RGB32);
        QPainter p(&image);
        p.scale(scale,scale);
        p.setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
        p.drawImage(QRect(0,64,660,371), background);
        QLinearGradient sky(0,0,0,352);
        sky.setColorAt(0, QColor("#f4f5fb"));
        sky.setColorAt(.47, QColor("#fff5ed"));
        sky.setColorAt(.7, QColor(255,233,215,238));
        sky.setColorAt(.9, QColor(255,213,181,40));
        sky.setColorAt(1, QColor(255,211,178,0));
        p.fillRect(image.rect(),sky);
        QLinearGradient bottom(0,336,0,420);
        bottom.setColorAt(0,QColor(19,17,42,0));
        bottom.setColorAt(1,QColor(19,17,42,227));
        p.fillRect(0,336,660,84,bottom);
        auto text = [&](QRect rect, int size, QFont::Weight weight, QColor color, const QString &value) {
            QFont font(QStringLiteral("PingFang SC"));
            font.setPixelSize(size);
            font.setWeight(weight);
            p.setFont(font);
            p.setPen(color);
            p.drawText(rect, Qt::AlignCenter, value);
        };
        text({0,25,660,44},32,QFont::Bold,QColor("#232335"),"FrameDeck");
        text({0,72,660,26},15,QFont::Medium,QColor("#4d4557"),"将左侧应用拖到右侧「应用程序」文件夹");
        p.setPen(QPen(QColor("#e45e42"),4.5,Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
        p.drawLine(294,184,366,184);
        p.drawPolyline(QPolygonF{{351,169},{366,184},{351,199}});
        text({0,378,660,25},13,QFont::DemiBold,Qt::white,version + "    /    Apple Silicon");
        p.end();
        const auto name = QStringLiteral("install%1.png").arg(scale == 1 ? "" : "@2x");
        if (!image.save(QDir(folder).filePath(name))) return false;
    }
    return true;
}

int main(int argc, char **argv) {
    if (argc==4 && QString::fromUtf8(argv[1])=="--dmg") {
        QGuiApplication app(argc,argv);
        return installer(app.arguments()[2],app.arguments()[3]) ? 0 : 5;
    }
    QCoreApplication app(argc,argv);
    if (argc != 2) return 2;
#ifdef Q_OS_WIN
    if (_setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
#endif
    const QDir icons(app.arguments().at(1));
    for (int edge : {16,32,128,256,512}) {
        const auto file = QString("icon_%1x%1").arg(edge);
        if (!icon(edge).save(icons.filePath(file+".png")) ||
            !icon(edge*2).save(icons.filePath(file+"@2x.png"))) return 3;
    }
    for (int frame=0; frame<288; ++frame) {
        const auto picture = evening(frame/287.);
        if (std::fwrite(picture.constBits(), 1, picture.sizeInBytes(), stdout) != size_t(picture.sizeInBytes()))
            return 4;
    }
}
