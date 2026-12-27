// This test drives only our own window. Run against the two synthetic 14 s test files.
#include "../app/player.h"
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QImage>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTest>
#include <QTextStream>
#include <QTimer>
#include <cmath>

int exerciseLibrary(QQuickWindow *window, const QDir &dir, const QString &phase);
int exercisePlayback(QQuickWindow *window, const QDir &dir);

namespace {
bool visibleFrame(QQuickWindow *w) {
    const auto frame = w->grabWindow();
    if (frame.isNull()) return false;
    // Both test clips have widely separated luma levels inside the video.
    int low = 255, high = 0;
    for (int y = 3; y <= 6; ++y) {
        for (int x = 2; x <= 8; ++x) {
            const auto val = qGray(frame.pixel(frame.width() * x / 10, frame.height() * y / 10));
            low = qMin(low, val);
            high = qMax(high, val);
        }
    }
    return (high - low) > 60;
}

int exercise(QQuickWindow *w, const QDir &dir) {
    QFile file(dir.filePath("smoke.log"));
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) return 2;
    QTextStream log(&file);
    auto *video = w->findChild<Player *>("player");
    auto *dock = w->findChild<QQuickItem *>("dock");
    auto capture = [&](const QString &name) {
        w->grabWindow().scaledToWidth(1120, Qt::SmoothTransformation).save(dir.filePath(name + ".png"));
    };
    auto check = [&](bool ok, const QString &what) {
        log << (ok ? "PASS " : "FAIL ") << what << Qt::endl;
        if (ok) return true;
        log << "active=" << w->isActive() << " visibility=" << w->visibility()
            << " message=" << w->property("lastMessage").toString() << Qt::endl;
        if (video)
            log << video->name() << " pos=" << video->position() << " len=" << video->duration()
                << " busy=" << video->busy() << " decoder=" << video->decoder() << Qt::endl;
        capture("failure");
        return false;
    };
    auto press = [&](Qt::Key key) {
        // Windows can drop activation when switching the test surface to fullscreen.
        // Do not deliver a window-scoped shortcut before Qt has signalled activation.
        if (!w->isActive()) {
            w->requestActivate();
            if (!QTest::qWaitForWindowActive(w, 3000)) {
                log << "FAIL test window lost activation" << Qt::endl;
                return;
            }
        }
        QTest::keyClick(w, key);
    };
    auto loaded = [&] { return video->duration() > 0 && !video->busy() && video->position() > 0.1; };
    if (!check(video && dock, "QML objects")) return 3;
    if (!check(QTest::qWaitForWindowExposed(w), "window exposed")) return 4;
    w->requestActivate();
    if (!check(QTest::qWaitForWindowActive(w), "window active")) return 23;
    if (!check(QTest::qWaitFor([&] { return w->property("rendererReady").toBool(); }, 6000),
               "OpenGL context ready")) return 5;
    if (QCoreApplication::arguments().size() == 1) {
        capture("empty");
        return 0;
    }
    if (!check(QTest::qWaitFor(loaded, 12000), "first video")) return 6;
    w->setProperty("folder", dir.absolutePath());
    QTest::qWait(300);
    capture("playback");
    if (!check(visibleFrame(w), "first frame visible")) return 7;
    bool hardware = true;
    auto observe = [&] {
        const auto method = video->decoder();
        hardware &= !method.isEmpty() && method != "no";
        log << video->name() << " hwdec=" << method << " dropped=" << video->drops()
            << " decoderDropped=" << video->decoderDrops() << Qt::endl;
    };
    observe();
    for (int i = 0; i < 10; ++i) {
        press(Qt::Key_F);
        if (!check(QTest::qWaitFor([&]{return w->visibility() == QWindow::FullScreen && !dock->isVisible();},3000),
                   "fullscreen with hidden dock")) return 8;
        press(Qt::Key_C);
        QTest::qWait(100);
        if (!check(dock->isVisible() && visibleFrame(w), "overlay and video")) return 9;
        if (i == 0) capture("fullscreen");
        press(Qt::Key_Escape);
        if (!check(QTest::qWaitFor([&]{return w->visibility() != QWindow::FullScreen && dock->isVisible();},3000),
                   "restore window")) return 10;
        QTest::qWait(90);
    }
    press(Qt::Key_Space);
    if (!check(QTest::qWaitFor([&] { return video->paused(); }), "pause")) return 11;
    auto *bar = w->findChild<QQuickItem *>("scrubber");
    if (!check(bar != nullptr, "timeline")) return 21;
    auto point = [&](double x) {
        return bar->mapToScene(QPointF(x * bar->width(), bar->height() / 2)).toPoint();
    };
    QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, point(0.25));
    QTest::mouseMove(w, point(0.5));
    QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, point(0.5));
    if (!check(QTest::qWaitFor([&] {
            return !video->busy() && std::abs(video->position() / video->duration() - 0.5) < 0.01;
        }, 5000), "drag timeline to middle")) return 22;
    for (int i = 0; i < 30; ++i) {
        const double position = (i * 7 % 11) + 0.25;
        video->jump(position);
        if (!check(QTest::qWaitFor([&] {
                return !video->busy() && std::abs(video->position() - position) < 0.05;
            }, 5000), "seek " + QString::number(i + 1))) return 12;
    }
    if (!check(visibleFrame(w), "visible after seeks")) return 13;
    press(Qt::Key_F);
    QTest::qWait(180);
    for (int i = 0; i < 10; ++i) {
        const auto before = video->source();
        const auto previous = w->property("saved").toString();
        const auto duration = video->duration();
        const auto t = i % 3 == 0 ? 0.25 : (i % 3 == 1 ? duration * 0.5 - 1.75 : duration - 0.75);
        video->jump(t);
        if (!check(QTest::qWaitFor([&] {
                return !video->busy() && std::abs(video->position() - t) < 0.2;
            }, 5000), "prepare G")) return 14;
        QElapsedTimer clock;
        clock.start();
        press(Qt::Key_G);
        const auto elapsed = clock.elapsed();
        const bool queued = w->property("pending").toInt() > 0;
        press(Qt::Key_Down);
        if (!check(queued && elapsed < 200, QString("G enqueued in %1 ms").arg(elapsed))) return 15;
        if (!check(QTest::qWaitFor([&] {return video->source()!=before && loaded();}, 10000),
                   "switched source")) return 16;
        if (i < 2) observe();
        if (!check(QTest::qWaitFor([&] {return !w->property("pending").toInt();}, 25000),
                   "job ended")) return 17;
        const auto saved = w->property("saved").toString();
        if (!check(previous != saved && QFileInfo(saved).exists() &&
                   QFileInfo(saved).fileName().startsWith(QFileInfo(before).completeBaseName()+"_"),
                   "saved original after switch: " + QFileInfo(saved).fileName())) return 18;
    }
    press(Qt::Key_Escape);
    const auto last = w->property("saved").toString();
    video->open(last, 0.0, false);
    if (!check(QTest::qWaitFor(loaded, 8000) && visibleFrame(w), "replayed last export")) return 19;
    if (!check(hardware, "hardware decoding both clips")) return 20;
    return 0;
}
} // namespace

void runSmoke(QQuickWindow *window, const QString &folder) {
    QTimer::singleShot(0, window, [window, folder] {
        const auto phase = qEnvironmentVariable("FRAMEDECK_LIBRARY_TEST");
        if (phase == "playback") {
            QCoreApplication::exit(exercisePlayback(window, QDir(folder)));
            return;
        }
        QCoreApplication::exit(phase.isEmpty() ? exercise(window, QDir(folder))
                                              : exerciseLibrary(window, QDir(folder), phase));
    });
}
