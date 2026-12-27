// Real Qt window + CoreAudio checks for the fixtures in scripts/test-macos.py.
#include "../app/player.h"
#include <QDir>
#include <QFile>
#include <QQuickWindow>
#include <QScreen>
#include <QTest>
#include <QTextStream>
#include <cmath>

namespace {
bool oriented(const QImage &frame, Player *p) {
    if (frame.isNull() || !p->window() || !p->width() || !p->height()) return false;
    // Map the 16:9 letterboxed picture into the full-resolution window capture.
    const QPointF center = p->mapToScene({p->width() / 2, p->height() / 2});
    const double width = qMin(p->width(), p->height() * 16 / 9);
    const QPointF offset(.38 * width, .35 * width * 9 / 16);
    const auto scale = double(frame.width()) / p->window()->width();
    const QPoint a = ((center - offset) * scale).toPoint();
    const QPoint b = ((center + offset) * scale).toPoint();
    if (!frame.rect().contains(a) || !frame.rect().contains(b)) return false;
    const auto red = frame.pixelColor(a), blue = frame.pixelColor(b);
    return red.red() > 165 && red.blue() < 80 && blue.blue() > 165 && blue.red() < 80;
}
}

int exercisePlayback(QQuickWindow *w, const QDir &dir) {
    QFile file(dir.filePath("playback.log"));
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) return 2;
    QTextStream log(&file);
    auto *p = w->findChild<Player *>("player");
    auto *bar = w->findChild<QQuickItem *>("scrubber");
    auto *dock = w->findChild<QQuickItem *>("dock");
    auto check = [&](bool ok, const QString &label) {
        log << (ok ? "PASS " : "FAIL ") << label << Qt::endl;
        if (!ok) {
            w->grabWindow().save(dir.filePath("failure.png"));
            log << "active=" << w->isActive() << " visibility=" << w->visibility()
                << " blocked=" << w->property("blocked").toBool() << Qt::endl;
            if (p) log << "position=" << p->position() << " busy=" << p->busy()
                       << " decoder=" << p->decoder() << " message="
                       << w->property("lastMessage").toString() << Qt::endl;
        }
        return ok;
    };
    if (!check(p && bar && dock && QTest::qWaitForWindowExposed(w), "window")) return 3;
    w->requestActivate();
    if (!check(QTest::qWaitForWindowActive(w, 10000), "active")) return 4;
    if (!check(QTest::qWaitFor([&] {
            return w->property("rendererReady").toBool() && !p->busy() &&
                   p->duration() > 11.9 && p->position() > .25;
        }, 15000), "playback started")) return 5;
    const auto mode = qEnvironmentVariable("FRAMEDECK_PLAYBACK_MODE");
    auto grab = [&](QString name) {
        auto image = w->grabWindow();
        if (!image.isNull()) image.scaledToWidth(1280, Qt::SmoothTransformation)
                                .save(dir.filePath(name + ".png"));
        return image;
    };
    const auto initialVideo = p->position();
    const auto initialAudio = p->getProperty("audio-pts").toDouble();
    const auto first = grab("start");
    QTest::qWait(2200);
    const auto next = grab("playing");
    const auto ao = p->getProperty("current-ao").toString();
    const auto audio = p->getProperty("audio-pts").toDouble();
    const auto codec = p->getProperty("video-format").toString();
    const auto width = p->getProperty("width").toInt();
    const auto height = p->getProperty("height").toInt();
    const auto rate = p->getProperty("audio-out-params/samplerate").toInt();
    log << "mode=" << mode << " codec=" << codec << " size=" << width << "x" << height
        << " hwdec=" << p->decoder() << " renderDrops=" << p->drops()
        << " decoderDrops=" << p->decoderDrops() << " dpr=" << w->devicePixelRatio()
        << " ao=" << ao << " hz=" << rate << " audio=" << initialAudio << "->" << audio
        << " video=" << initialVideo << "->" << p->position() << Qt::endl;
    if (!check(width == (mode == "uhd" ? 3840 : 1920) && height == width * 9 / 16 &&
               codec == (mode == "uhd" ? "hevc" : "h264"), "input")) return 6;
    const auto picture = p->mapRectToScene(p->boundingRect());
    const auto dpr = w->devicePixelRatio();
    const QRect center((picture.x() + picture.width() * .25) * dpr,
                       (picture.y() + picture.height() * .25) * dpr,
                       picture.width() * dpr / 2, picture.height() * dpr / 2);
    if (!check(oriented(first, p) && oriented(next, p) && first.copy(center) != next.copy(center) &&
               p->position() > initialVideo + 1.5, "moving picture and orientation")) return 7;
    if (!check(ao == "coreaudio" && rate > 0 && !p->muted() && p->soundLevel() > 0 &&
               audio > initialAudio + 1.5, "audio output clock")) return 8;
    if (mode == "software" && !check(p->decoder().isEmpty() || p->decoder() == "no",
                                    "software decoding")) return 9;
    // Count a separate steady interval. Window grabs and renderer warmup can
    // add presentation drops even when the decoder has no trouble keeping up.
    const auto start = p->position();
    const auto startAudio = p->getProperty("audio-pts").toDouble();
    const int renderDrops = p->drops(), decodeDrops = p->decoderDrops();
    QTest::qWait(5000);
    const auto played = p->position() - start;
    const auto sounded = p->getProperty("audio-pts").toDouble() - startAudio;
    log << "steadySeconds=" << played << " audioSeconds=" << sounded
        << " renderDrops=" << p->drops() - renderDrops
        << " decoderDrops=" << p->decoderDrops() - decodeDrops << Qt::endl;
    if (!check(played > 4.7 && sounded > 4.7 && std::abs(played - sounded) < .15,
               "steady playback")) return 23;
    auto key = [&](Qt::Key k) {
        if (!w->isActive()) {
            log << "waiting for window activation" << Qt::endl;
            w->requestActivate();
            if (!QTest::qWaitForWindowActive(w, 5000)) return;
        }
        QTest::keyClick(w, k);
    };
    auto point = [&](double x) {
        return bar->mapToScene({bar->width()*x, bar->height() / 2}).toPoint();
    };
    for (double x : {.78, .33, .90, .25}) {
        if (x == .33) {
            key(Qt::Key_K);
            if (!check(QTest::qWaitFor([&] { return p->paused(); }), "pause")) return 10;
        }
        QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, point(x == .25 ? .86 : x));
        if (x == .25) {
            QTest::qWait(150);
            QTest::mouseMove(w, point(x));
        }
        const auto target = bar->property("value").toDouble();
        QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, point(x));
        const bool landed = QTest::qWaitFor([&] {
            return !p->busy() && std::abs(p->position() - target) < .18;
        }, 5000);
        log << "slider=" << x << " target=" << target << " actual=" << p->position() << Qt::endl;
        if (!check(landed && std::abs(target / p->duration() - x) < .025, "seek")) return 11;
    }
    auto frame = [&](int n) {
        return QTest::qWaitFor([&] {
            return !p->busy() && p->paused() && std::abs(p->position() - n / 24.0) < .0001;
        }, 5000);
    };
    p->jump(3.25);
    if (!check(frame(78), "frame 78")) return 12;
    key(Qt::Key_Period);
    if (!check(frame(79), "step forward 79")) return 13;
    key(Qt::Key_Comma);
    if (!check(frame(78), "step back 78")) return 14;
    auto size = w->size();
    w->resize(960, 600);
    QTest::qWait(400);
    if (!check(w->size() == QSize(960, 600) && oriented(grab("resized"), p), "resize")) return 15;
    w->resize(size);
    QTest::qWait(400);
    if (!check(oriented(grab("paused"), p), "restore picture")) return 16;
    if (mode == "auto") {
        for (int i = 0; i < 10; ++i) {
            key(Qt::Key_F);
            // Cocoa may exclude the camera housing strip even in fullscreen.
            const bool entered = QTest::qWaitFor([&] {
                    return w->visibility() == QWindow::FullScreen && !dock->isVisible()
                        && w->width() == w->screen()->size().width()
                        && w->height() >= w->screen()->availableGeometry().height();
                }, 6000);
            QTest::qWait(850);
            const auto screen = w->screen()->size();
            log << "cycle=" << (i + 1) << " screen=" << screen.width() << "x" << screen.height()
                << " window=" << w->width() << "x" << w->height() << Qt::endl;
            if (!check(entered && w->height() <= screen.height(), "enter fullscreen")) return 17;
            if (!check(oriented(i == 0 ? grab("fullscreen") : w->grabWindow(), p),
                       "fullscreen picture")) return 18;
            key(Qt::Key_C);
            if (!check(QTest::qWaitFor([&] { return dock->isVisible(); }), "overlay")) return 19;
            QTest::qWait(120);
            if (i == 0) grab("overlay");
            key(Qt::Key_Escape);
            if (!check(QTest::qWaitFor([&] {
                    return w->visibility() != QWindow::FullScreen && dock->isVisible()
                        && w->size() == size;
                }, 6000), "exit fullscreen")) return 20;
            QTest::qWait(850);
            if (!check(oriented(w->grabWindow(), p), "window picture")) return 21;
        }
    }
    key(Qt::Key_K);
    if (!check(QTest::qWaitFor([&] { return !p->paused() && p->position() > 3.75; }),
               "resume")) return 22;
    log << "PASS playback" << Qt::endl;
    return 0;
}
