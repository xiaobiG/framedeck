#include "../app/player.h"
#include <QDir>
#include <QDragEnterEvent>
#include <QDropEvent>
#include <QFileInfo>
#include <QFileOpenEvent>
#include <QImage>
#include <QMimeData>
#include <QProcess>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTest>
#include <QTextStream>
#include <cmath>
#ifdef Q_OS_MACOS
#include "../app/updates.h"
#else
#include "../app/updates_win.h"
#include <QCryptographicHash>
#endif
#include "../app/waveform.h"
#include <QQmlContext>
#include <QQmlEngine>
#include <QWheelEvent>

namespace {
QQuickItem *findVisible(QQuickItem *parent, const QString &name) {
    if (!parent->isVisible()) return nullptr;
    if (parent->objectName()==name) return parent;
    for (auto *child : parent->childItems()) {
        if (auto *found=findVisible(child, name)) return found;
    }
    return nullptr;
}
}

// All paths, including the SQLite connection, are scoped to a new test directory.
// Restart phases use separate real processes and the same SQLite file.
int exerciseLibrary(QQuickWindow *w, const QDir &dir, const QString &phase) {
    QFile file(dir.filePath(phase + ".log"));
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) return 2;
    QTextStream log(&file);
    auto *p = w->findChild<Player *>("player");
    if (!p || !QTest::qWaitForWindowExposed(w)) return 3;
    // The macOS workflow addresses this window's controls directly. It does
    // not steal focus from another app or dispatch global keyboard events.
    if (!phase.startsWith("mac-") && !phase.startsWith("win-")) {
        w->requestActivate();
        if (!QTest::qWaitForWindowActive(w)) return 3;
    }
    auto prop = [&](const char *name) { return w->property(name); };
    auto capture = [&](const QString &name) {
        w->grabWindow().scaledToWidth(1120, Qt::SmoothTransformation).save(dir.filePath(name + ".png"));
    };
    auto check = [&](bool ok, const QString &label) {
        log << (ok ? "PASS " : "FAIL ") << label << Qt::endl;
        if (ok) return true;
        log << p->source() << " pos=" << p->position() << " paused=" << p->paused()
            << " busy=" << p->busy() << " index=" << prop("index").toInt()
            << " mode=" << prop("mode").toInt() << " directory=" << prop("directoryCount").toInt()
            << " temporary=" << prop("temporaryCount").toInt()
            << " active=" << w->isActive() << " blocked=" << prop("blocked").toBool()
            << " error=" << prop("scanError").toString() << Qt::endl;
        capture("failure-" + phase);
        return false;
    };
    auto wait = [&](auto predicate, const QString &label) {
        return check(QTest::qWaitFor(predicate, 9000), label);
    };
    auto click = [&](const char *name) {
        auto *item = findVisible(w->contentItem(),name);
        if (!item || !item->isVisible()) return false;
        QTest::mouseClick(w, Qt::LeftButton, Qt::NoModifier,
            item->mapToScene(item->boundingRect().center()).toPoint());
        return true;
    };
    auto at = [&](const QString &path) {
        return p->source() == path && !p->busy() && p->duration() > 1;
    };
    auto open = [&](const QString &path) {
        return QMetaObject::invokeMethod(w, "browse", Q_ARG(QVariant, QVariant(path)),
                                         Q_ARG(QVariant, QVariant(true)));
    };
    auto add = [&](const QStringList &paths) {
        QList<QUrl> urls;
        for (const auto &path : paths) urls << QUrl::fromLocalFile(path);
        QMimeData mime;
        mime.setUrls(urls);
        const QPoint pos(w->width()/2, w->height()/2);
        QDragEnterEvent enter(pos, Qt::CopyAction, &mime, Qt::LeftButton, Qt::NoModifier);
        QCoreApplication::sendEvent(w, &enter);
        QDropEvent drop(pos, Qt::CopyAction, &mime, Qt::LeftButton, Qt::NoModifier);
        QCoreApplication::sendEvent(w, &drop);
        return enter.isAccepted() && drop.isAccepted();
    };
    const auto root = dir.filePath("素材 库");
    const auto first = root + "/01 中文/同名.mp4";
    const auto second = root + "/02 第二组/同名.mp4";
    const auto t1 = dir.filePath("临时 A/同名.mp4");
    const auto t2 = dir.filePath("临时 B/同名.mp4");
    const auto output = dir.filePath("保存 目标");
    if (!wait([&] { return prop("rendererReady").toBool() && prop("settingsReady").toBool(); },
              "renderer and database ready")) return 4;

    auto *envelope = qobject_cast<Waveform *>(qmlContext(w)->contextProperty("audioEnvelope").value<QObject *>());
    if (!envelope) return 190;
#ifdef Q_OS_MACOS
    using Updates = MacUpdates;
#else
    using Updates = WindowsUpdates;
#endif
    auto *updates = qobject_cast<Updates *>(qmlContext(w)->contextProperty("updateService").value<QObject *>());
    if (!updates) return 191;
    if (phase.startsWith("mac-updates-") || phase.startsWith("win-updates-")) {
#ifdef Q_OS_MACOS
        const QByteArray release = R"({"draft":false,"prerelease":false,"tag_name":"macos-v1.10.2","assets":[)"
            R"({"name":"FrameDeck-1.10.2-macOS-arm64.dmg","size":5,"state":"uploaded","browser_download_url":)"
            R"("https://github.com/xiaobiG/framedeck/releases/download/macos-v1.10.2/FrameDeck-1.10.2-macOS-arm64.dmg"}]})";
        if (!check(MacUpdates::releaseVersion(release)=="1.10.2" && MacUpdates::releaseVersion("{}").isEmpty(),
                   "recognize only properly formed Mac releases")) return 192;
        for (const auto &[from,to] : QList<QPair<QByteArray,QByteArray>>{
             {"draft\":false","draft\":true"}, {"prerelease\":false","prerelease\":true"},
             {"macos-v","v"}, {"https://github.com/","https://other.invalid/"}, {"uploaded","open"},
             {"arm64","x64"}, {"1.10.2","1.10.2-rc1"}, {"size\":5","size\":0"}}) {
            if (!check(MacUpdates::releaseVersion(QByteArray(release).replace(from,to)).isEmpty(),
                       "reject invalid release: " + QString::fromUtf8(to))) return 193;
        }
#else
        const QByteArray hash = QCryptographicHash::hash("hello", QCryptographicHash::Sha256).toHex();
        const QByteArray release = R"({"draft":false,"prerelease":true,"tag_name":"v1.10.2","assets":[)"
            R"({"name":"FrameDeck-1.10.2-win64-portable.zip","size":5,"state":"uploaded","browser_download_url":)"
            R"("https://github.com/xiaobiG/framedeck/releases/download/v1.10.2/FrameDeck-1.10.2-win64-portable.zip",)"
            R"("digest":"sha256:)" + hash + R"("},{"name":"FrameDeck-1.10.2-win64-portable.zip.sha256",)"
            R"("size":100,"state":"uploaded","browser_download_url":)"
            R"("https://github.com/xiaobiG/framedeck/releases/download/v1.10.2/FrameDeck-1.10.2-win64-portable.zip.sha256"}]})";
        const auto best = Updates::latest("[" + QByteArray(release).replace("1.10.2","1.9.9") + "," +
            release + "," + QByteArray(release).replace("v1.", "macos-v9.") + "]");
        if (!check(best.version=="1.10.2", "Windows prerelease sorted numerically")) return 192;
        for (const auto &[from,to] : QList<QPair<QByteArray,QByteArray>>{
             {"draft\":false","draft\":true"}, {"v1.","macos-v1."}, {"sha256:", "md5:"},
             {"https://github.com/","https://other.invalid/"}, {"uploaded","open"}, {"zip.sha256","zip.txt"},
             {"win64","arm64"}, {"1.10.2","1.10.2-rc1"}, {"size\":5","size\":0"}}) {
            if (!check(Updates::latest("[" + QByteArray(release).replace(from,to) + "]").version.isEmpty(),
                       "reject invalid release: " + QString::fromUtf8(to))) return 193;
        }
        QFile zip(dir.filePath(best.file));
        auto write = [&](const QByteArray &bytes) {
            if (!zip.open(QIODevice::WriteOnly) || zip.write(bytes)!=bytes.size()) return false;
            zip.close();
            return true;
        };
        if (!check(write("hello") && Updates::matches(best, zip.fileName()) &&
                   write("wrong") && !Updates::matches(best, zip.fileName()), "verify local ZIP digest")) return 193;
#endif
        if (!check(!Updates::checkDue(1,86400) && Updates::checkDue(1,86401) &&
                   Updates::checkDue(0,500) && Updates::checkDue(234,100), "daily schedule and clock rollback"))
            return 194;
        if (!click("settingsButton") || !wait([&]{return findVisible(w->contentItem(),"openUpdates");},
                "preferences show updates")) return 195;
        QTest::qWait(160);
        if (!click("openUpdates") || !wait([&]{return findVisible(w->contentItem(),"autoUpdates");},
                "open update settings")) return 196;
        QTest::qWait(180);
        if (phase.endsWith("-online")) {
            if (!click("checkForUpdates") || !QTest::qWaitFor([&]{return !updates->checking();},20000)) return 197;
            log << updates->status() << Qt::endl;
            QTest::qWait(160);
            capture("online");
            return check(!updates->status().isEmpty() && !updates->status().startsWith("无法") &&
                         !updates->status().startsWith("未能") && !updates->status().contains("限制") &&
                         !updates->status().contains("上限") && !updates->automatic(),
                         "manual HTTPS check with automatic checks off") ? 0 : 198;
        }
        const bool enabling = phase.endsWith("-write");
        if (!check(!updates->signedUpdates() && !updates->downloads() && updates->automatic()!=enabling,
                   "restored update policy") || !click("autoUpdates")) return 199;
        QTest::qWait(800);
        capture(phase);
        return check(!updates->checking() && updates->automatic()==enabling && click("closeUpdates") &&
                     !prop("blocked").toBool(), "toggle and dismiss update settings") ? 0 : 200;
    }
    auto previewIs = [&](int level, bool mute, double speed) {
        return p->soundLevel()==level && p->muted()==mute && p->playbackSpeed()==speed &&
               p->getProperty("volume").toInt()==level && p->getProperty("mute").toBool()==mute &&
               p->getProperty("speed").toDouble()==speed;
    };
    if (phase.startsWith("mac-pref-") || phase.startsWith("win-pref-")) {
        const auto defaultFolder = Player::defaultClips();
        if (phase.endsWith("-corrupt"))
            return wait([&]{return previewIs(100,false,1) && !updates->automatic();},
                        "invalid preview values ignored and updates remain off") ? 0 : 121;
        if (phase.endsWith("-zero"))
            return wait([&]{return previewIs(0,false,1) && prop("folder")==defaultFolder;},
                        "zero volume and default destination restored") ? 0 : 122;
        if (phase.endsWith("-read")) {
            if (!wait([&]{return previewIs(37,true,1.25) && prop("folder")==output;},
                      "stored preview and output before playback")) return 123;
            if (!click("playDemo") || !wait([&]{return p->position()>.08 && previewIs(37,true,1.25);},
                      "first clip uses persisted preview")) return 124;
            if (!click("copySource") || !wait([&]{return !prop("pending").toInt() &&
                QFileInfo::exists(output+"/"+p->name());}, "save uses selected directory")) return 125;
#ifdef Q_OS_WIN
            p->toggle();
            p->jump(2.5);
            if (!wait([&]{return !p->busy() && std::abs(p->position()-2.5)<.04;}, "seek A") ||
                !click("setA")) return 125;
            p->jump(5.5);
            if (!wait([&]{return !p->busy() && std::abs(p->position()-5.5)<.04;}, "seek B") ||
                !click("setB") || !click("exportRange") || !wait([&]{return !prop("pending").toInt() &&
                QDir(output).entryList({"*.mp4"}).size()==2;}, "precision at muted 1.25x")) return 125;
            if (!click("quickClip") || !wait([&]{return !prop("pending").toInt() &&
                QDir(output).entryList({"*.mp4"}).size()==3;}, "quick clip to custom folder")) return 125;
            if (!QMetaObject::invokeMethod(w, "screenshot") || !wait([&]{return !p->frameBusy() &&
                QDir(output).entryList({"*.jpg"}).size()==1;}, "screenshot to custom folder")) return 125;
#endif
            if (!click("settingsButton") || !wait([&]{return findVisible(w->contentItem(),"resetDestination");},
                    "destination settings visible")) return 126;
            QTest::qWait(120);
            if (!click("resetDestination") || !check(prop("folder")==defaultFolder, "restore platform default") ||
                !click("closePreferences")) return 127;
            p->setVolume(18);
            if (!wait([&]{return previewIs(18,false,1.25);}, "positive volume unmutes")) return 128;
            p->setSpeed(1);
            p->setVolume(0);
            return wait([&]{return previewIs(0,false,1);}, "set zero volume before quit") ? 0 : 129;
        }
        if (!phase.endsWith("-write") ||
            !wait([&]{return previewIs(100,false,1) && prop("folder")==defaultFolder;}, "first run defaults"))
            return 130;
        if (!click("playDemo") || !wait([&]{return p->position()>.04;}, "playing preference fixture") ||
            !click("volumeControl") || !wait([&]{return std::abs(p->soundLevel()-50)<=2;}, "volume slider")) return 131;
        p->setVolume(37);
        if (!click("speedControl") || !wait([&]{return findVisible(w->contentItem(),"speed_1.25");},
            "rate list")) return 132;
        QTest::qWait(120);
        if (!click("speed_1.25") || !click("muteControl") ||
            !wait([&]{return previewIs(37,true,1.25);}, "custom volume, mute and speed")) return 133;
        auto *picker = w->findChild<QObject *>("destinationPicker");
        if (!picker || !click("settingsButton")) return 134;
        QTest::qWait(200);
        capture("settings");
        w->resize(860,530);
        QTest::qWait(180);
        capture("settings-small");
        if (!click("advanced")) return 135;
        QTest::qWait(180);
        capture("settings-advanced");
        if (!click("chooseDestination") || !wait([&]{return picker->property("visible").toBool();},
            "open directory picker from preferences")) return 136;
        if (!QMetaObject::invokeMethod(picker,"reject") || !wait([&]{return !prop("blocked").toBool() &&
            prop("folder")==defaultFolder;}, "cancel keeps default directory")) return 137;
        // Supply a synthetic folder to the real QML acceptance handler.
        if (!picker->setProperty("selectedFolder",QUrl::fromLocalFile(output)) ||
            !QMetaObject::invokeMethod(picker,"accepted")) return 138;
        return check(prop("folder")==output, "accept new default directory") ? 0 : 139;
    }
    auto *bar = findVisible(w->contentItem(), "scrubber");
    auto timeline = [&](const char *name) { return bar->property(name).toDouble(); };
    auto wheel = [&](double u, QPoint pixel, QPoint angle) {
        const auto pos = bar->mapToScene({bar->width() * u, bar->height()/2});
        QWheelEvent event(pos, w->mapToGlobal(pos), pixel, angle, Qt::NoButton, Qt::NoModifier,
                          Qt::NoScrollPhase, false);
        QCoreApplication::sendEvent(w, &event);
        return event.isAccepted();
    };
    if (phase == "win-switch") {
        const auto clips = qmlContext(w)->contextProperty("initialVideos").toStringList();
        if (clips.size() != 3 || !wait([&]{ return at(clips[0]) && envelope->available(); },
                                      "initial clip with audio")) return 180;
        auto *panel = findVisible(w->contentItem(), "playlist");
        auto *dock = findVisible(w->contentItem(), "dock");
        auto *title = findVisible(w->contentItem(), "videoTitle");
        bar = findVisible(w->contentItem(), "scrubber");
        if (!panel || !dock || !title || !bar) return 181;
        auto exercise = [&](bool film) {
            QTest::qWait(120); // Allow the requested resize or mode change to settle.
            const auto video = p->height(), list = panel->height(), top = dock->y();
            const auto titleY = title->mapToScene({0, 0}).y();
            const auto scrubber = bar->mapRectToScene(bar->boundingRect());
            qreal videoDelta = 0, listDelta = 0, dockDelta = 0, titleDelta = 0;
            bool barMoved = false;
            int frames = 0;
            QObject guard;
            // Sample during loading: a collapse and recovery can have identical endpoints.
            QObject::connect(p, &QQuickItem::heightChanged, &guard, [&] {
                videoDelta = qMax(videoDelta, qAbs(p->height() - video));
            });
            QObject::connect(w, &QQuickWindow::afterAnimating, &guard, [&] {
                ++frames;
                listDelta = qMax(listDelta, qAbs(panel->height() - list));
                dockDelta = qMax(dockDelta, qAbs(dock->y() - top));
                titleDelta = qMax(titleDelta, qAbs(title->mapToScene({0, 0}).y() - titleY));
                if (bar->mapRectToScene(bar->boundingRect()) != scrubber) barMoved = true;
            });
            auto thumbnailHeight = [&] {
                auto *cell = findVisible(w->contentItem(), "sample0");
                return cell && cell->property("sourceSize").toSize().width() > 1 ? cell->height() : 0;
            };
            auto ready = [&](int index) {
                const bool wave = film && index != 2;
                return at(clips[index]) && (p->audioStream() >= 0) == (index != 2) &&
                    bool(findVisible(w->contentItem(), "filmstrip")) == film &&
                    (!film || thumbnailHeight() > 0) &&
                    bool(findVisible(w->contentItem(), "waveform")) == wave && envelope->available() == wave;
            };
            QTest::keyClick(w, Qt::Key_Down);
            if (!wait([&]{ return ready(1); }, "next clip with audio")) return false;
            const auto withAudio = thumbnailHeight();
            const auto right = p->mapToScene({p->width()*.85, p->height()*.25}).toPoint();
            QTest::mouseMove(w, right);
            QTest::mouseClick(w, Qt::LeftButton, Qt::NoModifier, right);
            if (!wait([&]{ return ready(2); }, "right zone opens silent portrait clip")) return false;
            const bool expanded = thumbnailHeight() > withAudio;
            QTest::keyClick(w, Qt::Key_Up);
            QTest::keyClick(w, Qt::Key_Up);
            if (!wait([&]{ return ready(0); }, "rapid previous returns to first clip")) return false;
            QTest::qWait(100);
            log << w->width() << "x" << w->height() << " film=" << film << " full=" << prop("full").toBool()
                << " frames=" << frames
                << " max_delta_px video=" << videoDelta << " playlist=" << listDelta << " dock=" << dockDelta
                << " title=" << titleDelta << " scrubber_moved=" << barMoved << Qt::endl;
            return check(frames > 0 && !videoDelta && !listDelta && !dockDelta && !titleDelta && !barMoved,
                         "stable layout throughout video switches") &&
                   (!film || check(expanded, "silent thumbnails fill waveform space"));
        };
        if (!exercise(true)) return 182;
        w->resize(w->minimumSize());
        if (!exercise(true)) return 183;
        QTest::keyClick(w, Qt::Key_B, Qt::ControlModifier | Qt::ShiftModifier);
        if (!exercise(false)) return 184;
        QTest::keyClick(w, Qt::Key_B, Qt::ControlModifier | Qt::ShiftModifier);
        QTest::keyClick(w, Qt::Key_F);
        if (!wait([&]{ return prop("full").toBool(); }, "fullscreen switch test")) return 185;
        QTest::keyClick(w, Qt::Key_C);
        if (!wait([&]{ return dock->isVisible() && envelope->available(); }, "floating timeline")) return 186;
        return exercise(true) ? 0 : 187;
    }
    if (phase == "mac-envelope" || phase == "win-envelope") {
        const auto hour = dir.filePath("一小时.flac");
        const auto video = dir.filePath("无声.mp4");
        QElapsedTimer clock;
        clock.start();
        envelope->load(hour, 0, 3600);
        if (!check(QTest::qWaitFor([&] { return !envelope->loading(); }, 30000) &&
            envelope->available() && envelope->peakCount() == 360000 &&
            envelope->bars(0, 3598, 1).value(0).toInt()==0 &&
            envelope->bars(3599.5,3600,1).value(0).toInt()>1000, "hour peak budget and alignment")) return 160;
        log << "hour_ms=" << clock.elapsed() << " bins=" << envelope->peakCount() << Qt::endl;
        clock.restart();
        int last = 0;
        for (int i=0; i<100; ++i) last = envelope->bars(.01*i, 3600, 1000).last().toInt();
        log << "100_ranges_us=" << clock.nsecsElapsed()/1000 << " last=" << last << Qt::endl;
        envelope->load("", -1, 0);
        envelope->load(hour, 0, 3600);
        if (!wait([&]{return envelope->coverage()>0.;}, "initial audio chunk")) return 161;
        log << "cancel_at=" << envelope->coverage() << Qt::endl;
        envelope->load(video, 0, 12);
        if (!wait([&]{return envelope->failed() && !envelope->available();}, "invalid audio discarded")) return 162;
        envelope->load(hour, 0, 3600);
        QTest::qWait(50);
        envelope->load(dir.filePath("双轨.mkv"), 2, 12);
        if (!wait([&]{return !envelope->loading() && envelope->available();}, "replaced long scan")) return 163;
        QTest::qWait(240);
        return check(envelope->peakCount()==6000 && envelope->bars(0,1,1).value(0).toInt()==0 &&
            envelope->bars(4,5,1).value(0).toInt()>1000, "second stream with delay and no stale peaks") ? 0 : 164;
    }
    if (phase == "mac-silent" || phase == "win-silent") {
        if (!wait([&] { return p->position() > .04 && p->duration() > 11.9; }, "silent video")) return 191;
        QTest::qWait(320);
        if (!check(p->audioStream() < 0 && !findVisible(w->contentItem(), "waveform") &&
                   !envelope->available() && !envelope->loading(), "silent track collapsed")) return 192;
        p->mark(false);
        p->mark(true, true);
        p->moveMark(false, 2.11);
        if (!wait([&] { return !p->busy() && p->paused() && std::abs(p->markA()-52./24)<.0001 &&
                        p->markA()==p->position(); }, "VFR handle time")) return 165;
        p->moveMark(true, 3.11);
        if (!wait([&] { return !p->busy() && std::abs(p->markB()-76./24)<.0001; }, "VFR end frame")) return 166;
        p->moveMark(false, 3.15);
        if (!wait([&] { return !p->busy() && std::abs(p->markA()-52./24)<.0001; },
                  "same frame refused")) return 167;
        p->moveMark(false, 1.1);
        p->jump(5.25);
        if (!wait([&] { return !p->busy() && std::abs(p->position()-5.25)<.01 &&
            std::abs(p->markA()-52./24)<.0001; }, "new seek cancels pending trim")) return 168;
        p->moveMark(true,p->duration());
        return check(p->markB()==p->duration(), "exclusive end of file") ? 0 : 169;
    }
    if (phase == "mac-demo" || phase == "mac-preview" || phase == "win-demo" || phase == "win-preview") {
        if (!check(p->getProperty("autoload-files").isValid() && !p->getProperty("autoload-files").toBool(),
                   "no automatic sibling scan")) return 189;
        const bool demo = phase.endsWith("-demo");
        if (demo) {
            QTest::qWait(250);
            capture("start");
            if (!check(click("playDemo"), "play sample")) return 245;
        }
        auto sample = [&](const char *name) {
            auto *item = findVisible(w->contentItem(), name);
            return item && item->property("sourceSize").toSize().width() > 1;
        };
        QElapsedTimer elapsed;
        elapsed.start();
        if (!wait([&] { return p->position() > .04 && p->duration() > 11.95; }, "playing")) return 246;
        log << "playback_ms=" << elapsed.elapsed() << " format=" << p->videoInfo() << Qt::endl;
#ifdef Q_OS_WIN
        if (!wait([&]{auto *entries = findVisible(w->contentItem(), "entries");
                return entries && entries->height() >= 59;}, "playlist fits a full row")) return 179;
#endif
        if (!wait([&] {
            auto *strip = findVisible(w->contentItem(), "filmstrip");
            if (!strip) return false;
            const int count = strip->property("count").toInt();
            return count >= 6 && sample("sample0") && sample(qPrintable("sample" + QString::number(count-1)));
        }, "storyboard ready")) return 247;
        log << "samples_ms=" << elapsed.elapsed() << " decoder=" << p->decoder() << Qt::endl;
        if (!wait([&] { return !envelope->loading() && envelope->available() &&
                    findVisible(w->contentItem(), "waveform"); }, "audio envelope ready")) return 193;
        log << "waveform_ms=" << elapsed.elapsed() << Qt::endl;
        if (demo) {
            auto peak = [&](double a, double b) { return envelope->bars(a, b, 1).value(0).toInt(); };
            log << "silence=" << peak(0,.3) << " quiet=" << peak(5,5.3) << " crest=" << peak(6.4,7) << Qt::endl;
            if (!check(peak(0,.3)==0 && peak(6.4,7)>200 && peak(6.4,7) > 5*peak(5,5.3) &&
                       envelope->bars(0,12,4097).isEmpty(), "real silence and changing peaks")) return 194;
        }
        if (!wait([&]{ return p->position() >= 1.0; }, "warm-up")) return 248;
        const int rendered = p->drops(), decoded = p->decoderDrops();
        const double position = p->position();
        QTest::qWait(4500);
        log << "playback_delta=" << (p->position()-position) << " render_drop_delta="
            << (p->drops()-rendered) << " decoder_drop_delta=" << (p->decoderDrops()-decoded) << Qt::endl;
        if (!check(p->position() > position + 3.9, "clock advancing")) return 249;
        p->toggle();
        if (!wait([&] { return p->paused(); }, "paused")) return 250;
        auto mark = [&](double seconds, const char *name) {
            p->jump(seconds);
            return wait([&] { return !p->busy() && std::abs(p->position()-seconds)<.04; }, name) && click(name);
        };
        if (!mark(2.5,"setA") || !mark(9.25,"setB") || !prop("selectedRange").toBool()) return 251;
        bar = findVisible(w->contentItem(), "scrubber");
        if (!bar) return 252;
        p->jump(5.5);
        if (!wait([&] { return !p->busy() && std::abs(p->position()-5.5)<.04; }, "center")) return 253;
        QTest::mouseMove(w, QPoint(15, 10));
        QTest::qWait(300);
        capture("editor");
        elapsed.restart();
        QTest::mouseMove(w, bar->mapToScene({bar->width()*.85, bar->height()*.5}).toPoint());
        if (!wait([&] { return sample("hoverFrame"); }, "hover ready")) return 254;
        log << "hover_ms=" << elapsed.elapsed() << Qt::endl;
        QTest::qWait(100);
        capture("preview");
        if (!check(p->paused() && std::abs(p->position()-5.5)<.04, "stable preview")) return 255;
        if (!demo) return 0;
        if (!check(wheel(.375, {}, {0,360}) && std::abs(timeline("from")-2.25)<.02 &&
                   std::abs(timeline("to")-8.25)<.02, "wheel keeps cursor time")) return 195;
        if (!check(wheel(.5, {-120,0}, {}) && timeline("from")>2.6 &&
                   std::abs(timeline("span")-6)<.01, "horizontal pan")) return 196;
        auto *rail = findVisible(w->contentItem(), "overview");
        if (!rail) return 197;
        auto pt = [&](double u) { return rail->mapToScene({rail->width()*u, 5}).toPoint(); };
        QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, pt(.46));
        QTest::mouseMove(w, pt(.56));
        QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, pt(.56));
        if (!check(timeline("from")>3.5 && p->position()==5.5, "overview pans without seeking")) return 198;
        const auto middle = timeline("from") + timeline("span")*.5;
        QTest::mouseClick(w, Qt::LeftButton, Qt::NoModifier,
                          bar->mapToScene({bar->width()*.5,bar->height()*.5}).toPoint());
        if (!wait([&]{return !p->busy() && std::abs(p->position()-middle)<.06;},
                  "absolute position in zoomed view")) return 199;
        if (!click("fitSelection") || !check(timeline("zoom")>1.3 && timeline("from")<2.5 &&
            timeline("to")>9.25, "fit both markers")) return 200;
        QTest::mouseMove(w, QPoint(15,10));
        QTest::qWait(500);
        capture("zoom");
        auto *grip = findVisible(w->contentItem(), "gripA");
        if (!grip) return 171;
        const QPoint anchor = grip->mapToScene(grip->boundingRect().center()).toPoint();
        QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, anchor);
        QTest::mouseMove(w, anchor+QPoint(102,0));
        if (!wait([&]{return !prop("canClip").toBool() && sample("hoverFrame");}, "handle preview")) return 172;
        QTest::qWait(130);
        capture("drag");
        QMetaObject::invokeMethod(bar, "cancelEdit");
        QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, anchor+QPoint(102,0));
        if (!check(p->markA()==2.5 && !p->busy() && prop("canClip").toBool(), "drag cancelled")) return 173;
        if (!click("zoomIn") || !check(timeline("zoom")>2.6 && click("zoomOut"), "zoom controls")) return 174;
#ifdef Q_OS_WIN
        if (!QMetaObject::invokeMethod(w, "screenMode") || !wait([&]{return prop("full").toBool();}, "fullscreen"))
            return 176;
        w->setProperty("overlay", true);
        if (!wait([&]{return sample("sample0") && findVisible(w->contentItem(), "gripB");},
                  "fullscreen editor")) return 177;
        capture("fullscreen");
        if (!QMetaObject::invokeMethod(w, "screenMode") || !wait([&]{return !prop("full").toBool();}, "windowed"))
            return 178;
#endif
        const auto silent = dir.filePath("无声.mp4");
        if (!add({silent}) || !wait([&] { return at(silent) && timeline("zoom")==1 &&
            p->markA()<0 && p->markB()<0 && p->audioStream()<0 && !envelope->available() &&
            !findVisible(w->contentItem(), "waveform"); }, "switch resets timeline and peaks")) return 175;
        return 0;
    }
#ifdef Q_OS_MACOS
    if (phase == "mac-finder") {
        return wait([&] {return at(t2) && prop("temporaryCount").toInt()==1 &&
                     prop("isTemporary").toBool();}, "Launch Services opened the video") ? 0 : 235;
    }
    if (phase == "mac-missing") {
        if (!wait([&] {return !prop("scanning").toBool() && !prop("scanError").toString().isEmpty()
            && !prop("media").toBool() && prop("folder").toString().isEmpty();},
            "unavailable folders do not silently change destination")) return 236;
        return open(root) && wait([&] {return at(second) && p->paused() &&
            std::abs(p->position()-6.25)<.06;}, "select available directory again") ? 0 : 237;
    }
    if (phase == "mac-locked") {
        p->setVolume(83);
        updates->setAutomatic(true);
        return check(w->title().contains("临时模式") && !prop("media").toBool() && !updates->automatic(),
                     "second instance uses temporary storage") ? 0 : 220;
    }
    if (phase == "mac-recover") {
        if (!wait([&] {return prop("taskOpen").toBool() && prop("taskCount").toInt()==1 &&
            !prop("pending").toInt();}, "interrupted job requires manual action")) return 221;
        QTest::qWait(150);
        if (!click("cancel_1")) return 222;
        return check(!prop("pending").toInt(), "discard interrupted request") ? 0 : 223;
    }
    if (phase == "mac-cancel" || phase == "mac-wait" || phase == "mac-interrupt") {
        if (!add({root}) || !wait([&] { return at(first); }, "exit fixture")) return 224;
        p->toggle();
        if (!wait([&] {return p->paused();}, "pause exit fixture")) return 225;
        p->jump(5.25);
        if (!wait([&] {return !p->busy() && std::abs(p->position()-5.25)<.001;}, "exit seek") ||
            !click("quickClip")) return 226;
        if (phase == "mac-interrupt") {
            // Finish the isolated test process without sending a window-close request.
            // The database worker flushes the journal in library.finish().
            return check(prop("pending").toInt()==1, "unresolved directory request") ? 0 : 227;
        }
        if (!click("quickClip") || !check(prop("pending").toInt()==2, "two queued requests")) return 228;
        QEvent quit(QEvent::Quit);
        QCoreApplication::sendEvent(qApp, &quit);
        if (!wait([&] { return prop("closingPrompt").toBool() && !quit.isAccepted(); },
                  "application quit intercepted")) return 229;
        QTest::qWait(100); // Wait for the first layout of the modal buttons.
        if (!click("exitReturn") || !wait([&] {return !prop("blocked").toBool() && w->isVisible();},
                                        "return keeps window open")) return 230;
        if (w->close() || !wait([&] {return prop("closingPrompt").toBool();}, "window close intercepted"))
            return 231;
        QTest::qWait(80);
        if (!click(phase=="mac-wait" ? "exitWait" : "exitCancel")) return 232;
        if (!wait([&] { return !prop("hasWork").toBool() && !w->isVisible(); }, "drained before close"))
            return 233;
        for (int i=1; i<=2; ++i) {
            QVariant status;
            QMetaObject::invokeMethod(w, "taskStatus", Q_RETURN_ARG(QVariant,status), Q_ARG(QVariant,QVariant(i)));
            if (!check(status.toString()==(phase=="mac-wait" ? "已完成" : "已取消"),
                       "exit task " + QString::number(i))) return 234;
        }
        return 0;
    }
    if (phase == "mac-workflow") {
        auto seek = [&](double t) {
            if (!p->paused()) p->toggle();
            if (!wait([&] { return p->paused() && !p->busy(); }, "pause")) return false;
            p->jump(t);
            return wait([&] { return !p->busy() && std::abs(p->position()-t)<.001; },
                        "seek " + QString::number(t));
        };
        auto done = [&](int n) {
            return wait([&] { return prop("taskCount").toInt()==n && !prop("pending").toInt(); },
                        "queue drained") && check(!prop("taskOpen").toBool() &&
                         QFileInfo::exists(prop("saved").toString()), "saved " + prop("lastMessage").toString());
        };
        auto press = [&](const char *name) { return check(click(name), name); };
        if (!check(!prop("media").toBool() && !QFileInfo::exists(dir.filePath("Clips")),
                   "fresh data and lazy output")) return 201;
        capture("empty");
        if (!add({root}) || !wait([&] { return at(first) && !prop("scanning").toBool() &&
            prop("directoryCount").toInt()==2 && p->position()>.04; }, "dropped folder filters entries")) return 202;
        if (!seek(5.25) || !press("quickClip") || !check(prop("pending").toInt()==1,
            "quick clip in flight")) return 203;
        if (!QMetaObject::invokeMethod(w, "choose", Q_ARG(QVariant,QVariant(1)),
                                      Q_ARG(QVariant,QVariant(false))) ||
            !wait([&] { return at(second); }, "switch video during export") || !done(1)) return 204;
        if (!QMetaObject::invokeMethod(w, "setOutput", Q_ARG(QVariant,QVariant(output))) ||
            !seek(3.) || !press("setA") || !seek(4.5) || !press("setB")) return 205;
        p->setSpeed(1.5);
        if (!p->muted()) p->toggleMute();
        if (!wait([&] { return p->muted() && p->playbackSpeed()==1.5 && prop("selectedRange").toBool(); },
                  "muted 1.5x preview with A/B")) return 206;
        auto ready = [&](const char *name) {
            const auto *image = findVisible(w->contentItem(), name);
            return image && image->property("sourceSize").toSize().width() > 1;
        };
        if (!wait([&] { return ready("sample0") && ready("sample5"); }, "native thumbnail strip")) return 240;
        QTest::qWait(180);
        capture("selection");
        bar = findVisible(w->contentItem(), "scrubber");
        if (!bar || !press("fitSelection") || !check(timeline("zoom")>6 &&
            timeline("from") < 3 && timeline("to")>4.5, "magnified selection")) return 241;
        auto drag = [&](bool end, double time, double expected) {
            auto *item = findVisible(w->contentItem(), end ? "gripB" : "gripA");
            if (!item) return false;
            const auto pt = item->mapToScene(item->boundingRect().center()).toPoint();
            const double old = end ? p->markB() : p->markA();
            const auto drop = pt + QPoint(qRound((time-old)/timeline("span") * bar->width()),0);
            QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, pt);
            QTest::mouseMove(w, drop);
            if (!check(!prop("canClip").toBool() && bar->property("editing").toBool() &&
                       (end ? p->markB() : p->markA())==old && !p->busy(),
                       "drag previews without writing")) return false;
            QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, drop);
            if (!wait([&]{return !p->busy() && p->paused() && !bar->property("editing").toBool();},
                      "drag settled")) return false;
            log << "drag=" << time << " actual=" << p->position() << " A=" << p->markA()
                << " B=" << p->markB() << Qt::endl;
            return check(std::abs((end ? p->markB() : p->markA())-expected)<.0001,
                         old==expected ? "crossing refused" : "handle snaps to displayed frame");
        };
        if (!drag(false, 4.60, 3.) || !drag(false, 3.24, 3.25) ||
            !drag(true, 4.24, 4.25)) return 176;
        QTest::mouseMove(w, QPoint(10,8));
        QTest::qWait(450);
        capture("trimmed");
        if (!press("fitAll") || !check(timeline("zoom")==1, "full timeline")) return 177;
        QTest::qWait(240);
        const double before = p->position();
        QTest::mouseMove(w, bar->mapToScene({bar->width()*.72, bar->height()*.5}).toPoint());
        if (!wait([&] { return ready("hoverFrame"); }, "native hover image") ||
            !check(p->position() == before && !p->busy(), "hover does not seek")) return 242;
        capture("hover");
        const auto size = w->size();
        QTest::mouseMove(w, QPoint(8, 10));
        w->resize(860, 530);
        QTest::qWait(360);
        capture("small");
        w->resize(size);
        QTest::qWait(320);
        auto *action = w->findChild<QObject *>("preciseAction");
        if (!check(action && action->property("enabled").toBool() &&
                   QMetaObject::invokeMethod(action, "trigger"), "export from macOS menu") || !done(2)) return 207;
        if (!press("tasksButton") || !wait([&] {
            auto *method = findVisible(w->contentItem(), "jobMethod_2");
            return method && method->property("text").toString().contains("h264_videotoolbox");
        }, "task confirms Apple hardware encoding") || !press("tasksButton")) return 243;
        const auto point = [bar](double x) {
            return bar->mapToScene({bar->width()*x, bar->height()/2}).toPoint();
        };
        QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, point(.86));
        QTest::qWait(110);
        QTest::mouseMove(w, point(.25));
        QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, point(.25));
        if (!wait([&] { return !p->busy() && std::abs(p->position()-3.) < .18; },
                  "filmstrip scrub to 25%") || !check(std::abs(p->markA()-3.25)<.001 &&
                  std::abs(p->markB()-4.25)<.001, "scrubbing keeps A/B")) return 244;
        if (!press("copySource") || !done(3) || !press("copySource") || !done(4)) return 208;
        auto *zones = w->findChild<QQuickItem *>("zones");
        if (!zones || !seek(6.25)) return 209;
        const QPoint pos = zones->mapToScene({zones->width()*.4, zones->height()*.5}).toPoint();
        for (int i=0; i<3; ++i) {
            if (i==2 && (!press("settingsButton") || !wait([&]{return prop("blocked").toBool();},
                        "preferences open") || !press("png1"))) return 210;
            if (i==2) {
                QTest::mouseClick(w, Qt::LeftButton, Qt::NoModifier, QPoint(15, 15));
                if (!wait([&] {return !prop("blocked").toBool();}, "preferences closed")) return 211;
            }
            p->QObject::setProperty("clipboardPng", QByteArray());
            QTest::mouseMove(w, pos);
            QTest::mouseClick(w, Qt::RightButton, Qt::NoModifier, pos);
            if (!wait([&] {return !p->frameBusy() && QImage::fromData(
                    p->QObject::property("clipboardPng").toByteArray(),"PNG").size()==QSize(640,360);},
                    "source image copied to test clipboard")) return 212;
        }
        QFile clipboard(dir.filePath("clipboard.png"));
        const auto bytes = p->QObject::property("clipboardPng").toByteArray();
        if (!clipboard.open(QFile::WriteOnly | QFile::NewOnly) || clipboard.write(bytes)!=bytes.size()) return 218;
        clipboard.close();
        if (!press("modeControl") || !check(prop("mode").toInt()==1, "playlist mode")) return 213;
        QFileOpenEvent firstFile(t1), secondFile(t2);
        QCoreApplication::sendEvent(qApp, &firstFile);
        QCoreApplication::sendEvent(qApp, &secondFile);
        if (!wait([&] {return at(t1) && prop("temporaryCount").toInt()==2;},
                  "Finder file-open batch in order")) return 214;
        if (!add({t2, dir.filePath(".ignore.mp4")}) ||
            !wait([&]{return at(t2) && prop("temporaryCount").toInt()==3;}, "drop and skip hidden file")) return 215;
        if (!press("directoryTab") || !wait([&] {return at(second) && p->paused() &&
            std::abs(p->position()-6.25)<.06;}, "directory position survives temporary inputs")) return 216;
        if (!press("tempTab") || !wait([&]{return at(t2);}, "quit with temporary list active")) return 217;
        return 0;
    }
#endif
    if (phase == "formats" || phase == "format-restore") {
        const auto webm = dir.filePath("网络样片.webm");
        const auto multi = dir.filePath("多音轨.mkv");
        auto key = [&](Qt::Key k) {
            if (!w->isActive()) {
                w->requestActivate();
                if (!QTest::qWaitForWindowActive(w)) return;
            }
            QTest::keyClick(w,k);
        };
        auto settings = [&](const char *name) {
            if (!click("settingsButton") || !wait([&]{return prop("blocked").toBool();},"open preferences")) return false;
            QTest::qWait(150);
            capture(QString("settings-") + name);
            if (!click(name)) return false;
            key(Qt::Key_Escape);
            return wait([&]{return !prop("blocked").toBool();},"apply format");
        };
        auto mark = [&]{
            for (double t : {2.25,3.25}) {
                p->jump(t);
                if (!wait([&]{return !p->busy();},"position ready")) return false;
                key(t<3 ? Qt::Key_BracketLeft : Qt::Key_BracketRight);
            }
            log << "A=" << p->markA() << " B=" << p->markB() << Qt::endl;
            return prop("selectedRange").toBool();
        };
        auto finished = [&](int count, const QString &ext) {
            bool ok = QTest::qWaitFor([&]{return prop("taskCount").toInt()==count &&
                prop("pending").toInt()==0;},20000);
            log << prop("lastMessage").toString() << " " << prop("saved").toString() << Qt::endl;
            return check(ok && prop("saved").toString().endsWith(ext) &&
                QDir(output).entryList(QDir::Files).size()==count,"export " + ext);
        };
        if (phase == "format-restore") {
            auto *button = findVisible(w->contentItem(),"settingsButton");
            return check(button && button->property("text").toString().contains("MKV"),"format persisted on restart") ? 0 : 201;
        }
        if (!QMetaObject::invokeMethod(w,"setOutput",Q_ARG(QVariant,QVariant(output)))) return 202;
        if (!add({webm,multi}) || !wait([&]{return at(webm);},"WebM loads")) return 203;
        key(Qt::Key_K);
        if (!wait([&]{return p->paused();},"paused") || !mark()) return 204;
        key(Qt::Key_G);
        key(Qt::Key_F5);
        w->resize(860,530);
        QTest::qWait(150);
        if (!settings("output2") || !finished(2,".mp4")) return 205;
        key(Qt::Key_G);
        if (!finished(3,".webm") || !settings("output1")) return 206;
        key(Qt::Key_Down);
        if (!wait([&]{return at(multi);},"multi-track loads")) return 207;
        key(Qt::Key_K);
        if (!wait([&]{return p->paused();},"paused") || !mark()) return 208;
        key(Qt::Key_F5);
        if (!check(!prop("blocked").toBool(),"no audio or subtitle prompt") || !finished(4,".mkv")) return 209;
        if (!settings("automatic0")) return 213;
        key(Qt::Key_F5);
        if (!wait([&]{return prop("blocked").toBool();},"manual track prompt")) return 214;
        key(Qt::Key_Escape);
        if (!wait([&]{return !prop("blocked").toBool() && prop("taskCount").toInt()==4;},"cancelled before submission")) return 210;
        key(Qt::Key_F5);
        QTest::qWait(200);
        auto *combo=findVisible(w->contentItem(),"soundtrack");
        if (!check(combo && combo->property("count").toInt()==2,"two audio options")) return 211;
        combo->setProperty("currentIndex",1);
        capture("tracks");
        if (!click("confirmTracks") || !finished(5,".mkv")) return 212;
        return 0;
    }

    if (phase == "smart") {
        const auto hdr = dir.filePath("高动态.mp4");
        const auto target = dir.filePath("成品");
        if (!dir.mkdir("成品") || !QMetaObject::invokeMethod(w,"setOutput",Q_ARG(QVariant,QVariant(target)))) return 154;
        if (!add({t1,hdr}) || !wait([&]{return at(t1);}, "smart fixture")) return 155;
        auto key = [&](Qt::Key k) {
            if (!w->isActive()) {
                w->requestActivate();
                if (!QTest::qWaitForWindowActive(w)) return;
            }
            QTest::keyClick(w,k);
        };
        auto range = [&](double a, double b) {
            p->jump(a);
            if (!wait([&]{return !p->busy();},"A ready")) return false;
            key(Qt::Key_BracketLeft);
            p->jump(b);
            if (!wait([&]{return !p->busy();},"B ready")) return false;
            key(Qt::Key_BracketRight);
            key(Qt::Key_F5);
            return check(prop("pending").toInt()==1, "F5 submits") &&
                check(QTest::qWaitFor([&]{return prop("pending").toInt()==0;},20000), "worker finished");
        };
        key(Qt::Key_K);
        if (!wait([&]{return p->paused();}, "pause source") || !range(3.25,8.25)) return 156;
        key(Qt::Key_T);
        const auto method = [&]{
            auto *label=findVisible(w->contentItem(),"jobMethod_"+QString::number(prop("taskCount").toInt()));
            return label ? label->property("text").toString() : QString();
        };
        QTest::qWait(200);
        log << method() << Qt::endl;
        if (!check(method().contains("复制 96 帧") && method().contains("重编码 24 帧"), "drawer describes smart splice")) return 157;
        capture("smart");
        key(Qt::Key_T);
        const auto outputFile = prop("saved").toString();
        if (!add({outputFile}) || !wait([&]{return at(outputFile);},"reopen smart result in mpv")) return 158;
        key(Qt::Key_K);
        if (!wait([&]{return p->paused();},"pause smart result")) return 159;
        for (double t : {0.75,4.75,0.5,2.0}) {
            p->jump(t);
            if (!wait([&]{return at(outputFile) && std::abs(p->position()-t)<.01;},"seek across seams")) return 160;
        }
        key(Qt::Key_Up);
        if (!wait([&]{return at(hdr);}, "switch to HDR")) return 171;
        key(Qt::Key_K);
        if (!wait([&]{return p->paused();},"pause HDR")) return 172;
        p->jump(1.0);
        if (!wait([&]{return at(hdr) && p->paused();}, "open PQ video")) return 161;
        log << "gamma=" << p->getProperty("video-params/gamma").toString() << Qt::endl;
        key(Qt::Key_S);
        if (!wait([&]{return !p->frameBusy() &&
            QFileInfo::exists(target+"/高动态_00-00-01.000.png");}, "saved mapped HDR PNG, settings restored")) return 162;
        if (!range(.5,1.5)) return 163;
        if (!check(prop("saved").toString().contains("高动态"),"HDR F5 output exists")) return 164;
        if (!click("settingsButton") || !wait([&]{return prop("blocked").toBool();},"open output settings")) return 165;
        QTest::qWait(150);
        if (!click("advanced")) return 169;
        QTest::qWait(150);
        if (!click("sdr1") || !click("smart0") || !click("hardware0")) return 166;
        key(Qt::Key_Escape);
        if (!wait([&]{return !prop("blocked").toBool();}, "apply output preferences")) return 167;
        if (!range(.5,1.5)) return 168;
        key(Qt::Key_T);
        QTest::qWait(200);
        log << method() << Qt::endl;
        if (!check(method().contains("libx264") && method().contains("BT.709"), "SDR software preference reaches Rust")) return 169;
        capture("hdr-methods");
        return 0;
    }

    if (phase == "gestures") {
        const auto file = dir.filePath("帧号 样本.mp4");
        if (!add({file,t1}) || !wait([&]{ return at(file); }, "gesture fixture")) return 130;
        if (!QMetaObject::invokeMethod(w,"setOutput",Q_ARG(QVariant,QVariant(output)))) return 131;
        auto *bar = findVisible(w->contentItem(),"scrubber");
        auto *pad = findVisible(w->contentItem(),"zones");
        if (!bar || !pad) return 132;
        auto point = [](QQuickItem *item, double x, double y) {
            return item->mapToScene({item->width()*x,item->height()*y}).toPoint();
        };
        auto tap = [&](double x, double y, Qt::MouseButton button = Qt::LeftButton) {
            if (!w->isActive()) {
                w->requestActivate();
                if (!QTest::qWaitForWindowActive(w)) return;
            }
            QTest::mouseMove(w,point(pad,x,y));
            QTest::mouseClick(w,button,Qt::NoModifier,point(pad,x,y));
        };
        auto key = [&](Qt::Key k) {
            if (!w->isActive()) {
                w->requestActivate();
                if (!QTest::qWaitForWindowActive(w)) return;
            }
            QTest::keyClick(w,k);
        };
        bool stable = true;
        int refreshes = 0;
        QObject guard;
        QObject::connect(w, &QQuickWindow::afterAnimating, &guard, [&]{
            if (!p->busy() || !p->duration() || bar->property("pressed").toBool()) return;
            ++refreshes;
            if (std::abs(bar->property("value").toDouble()-p->displayPosition()) > .002) stable=false;
        });
        for (const auto x : {.78, .33, .9, .25}) {
            if (x == .33) {
                tap(.9,.5,Qt::RightButton);
                if (!wait([&]{return p->paused();},"right third pauses")) return 133;
            }
            const auto end = point(bar,x,.5);
            QTest::mousePress(w,Qt::LeftButton,Qt::NoModifier,x == .25 ? point(bar,.86,.5) : end);
            if (x == .25) {
                QTest::qWait(150);
                QTest::mouseMove(w,end);
            }
            const auto target = bar->property("value").toDouble();
            QTest::mouseRelease(w,Qt::LeftButton,Qt::NoModifier,end);
            log << "release " << target << " -> " << bar->property("value").toDouble() << Qt::endl;
            if (!check(std::abs(bar->property("value").toDouble()-target)<.002 &&
                       std::abs(target/p->duration()-x)<.03,"release keeps requested position") ||
                !wait([&]{return at(file) && std::abs(p->position()-target)<.18;}, "confirmed frame")) return 134;
        }
        p->jump(1); p->jump(8); p->jump(5.25);
        if (!check(p->displayPosition()==5.25 && p->snapshot().isEmpty(), "latest seek blocks stale snapshots") ||
            !wait([&]{return at(file) && p->position()==5.25;}, "coalesced seeks") ||
            !check(stable,QString("no stale refresh (%1 busy refreshes)").arg(refreshes))) return 135;
        QTest::mousePress(w,Qt::LeftButton,Qt::NoModifier,point(pad,.4,.85));
        QTest::mouseMove(w,point(pad,.9,.5));
        QTest::mouseRelease(w,Qt::LeftButton,Qt::NoModifier,point(pad,.9,.5));
        if (!wait([&]{return at(file) && std::abs(p->position()-6)<.06;}, "drag stays in original zone")) return 136;
        tap(.59,.25);
        if (!wait([&]{return at(file) && std::abs(p->position()-7)<.09;}, "fine seek +1 s")) return 137;
        auto shot = [&](double x, const QString &filter, int count) {
            tap(x,.5,Qt::RightButton);
            return wait([&]{
                return QDir(output).entryList({filter},QDir::Files).size()==count &&
                    QImage::fromData(p->QObject::property("clipboardPng").toByteArray(),"PNG").size()==QSize(640,360);
            }, filter+" original size");
        };
        if (!shot(.4,"*.jpg",1) || !shot(.6,"*.jpg",2)) return 138;
        if (!click("settingsButton") || !wait([&]{return prop("blocked").toBool();},"preferences")) return 139;
        QTest::qWait(150);
        capture("preferences");
        if (!click("png1") || !click("zones0")) return 140;
        key(Qt::Key_Escape);
        if (!wait([&]{return !prop("blocked").toBool() && !pad->property("zones").toBool();}, "classic click mode")) return 141;
        tap(.8,.5);
        if (!wait([&]{return at(file) && !p->paused();},"classic toggle")) return 142;
        key(Qt::Key_K);
        if (!wait([&]{return p->paused();},"paused before PNG") || !click("settingsButton")) return 143;
        QTest::qWait(100);
        if (!click("zones1")) return 144;
        key(Qt::Key_Escape);
        if (!wait([&]{return !prop("blocked").toBool() && pad->property("zones").toBool();}, "zones restored")) return 145;
        key(Qt::Key_F);
        if (!wait([&]{return prop("full").toBool() && pad->width() == w->width()
                          && pad->height() == w->height();},"full screen zones")) return 146;
        QTest::qWait(200);
        if (!shot(.4,"*.png",1)) return 147;
        key(Qt::Key_C);
        QTest::qWait(100);
        auto *dock = findVisible(w->contentItem(),"dock");
        auto *grip = findVisible(w->contentItem(),"dockGrip");
        if (!dock || !grip) return 148;
        const auto start = point(grip,.5,.5);
        const auto to = start - QPoint(0,120);
        QTest::mousePress(w,Qt::LeftButton,Qt::NoModifier,start);
        QTest::mouseMove(w,to);
        QTest::mouseRelease(w,Qt::LeftButton,Qt::NoModifier,to);
        if (!wait([&]{return std::abs(point(grip,.5,.5).y()-to.y())<=2;}, "move full screen dock")) return 149;
        capture("dock");
        QTest::mouseClick(w,Qt::RightButton,Qt::NoModifier,point(dock,.98,.95));
        QTest::qWait(100);
        if (!check(p->paused(),"dock consumes right clicks")) return 150;
        key(Qt::Key_C);
        p->jump(2.1);
        tap(.85,.5);
        if (!wait([&]{return at(t1) && p->displayPosition()==p->position();},"next clears old seek")) return 151;
        tap(.15,.5);
        if (!wait([&]{return at(file);},"previous in full screen")) return 152;
        return 0;
    }

    if (phase == "precision") {
        const auto file = dir.filePath("帧号 样本.mp4");
        auto press = [&](Qt::Key key, Qt::KeyboardModifiers mod = Qt::NoModifier) {
            if (!w->isActive()) {
                w->requestActivate();
                if (!QTest::qWaitForWindowActive(w)) return;
            }
            QTest::keyClick(w, key, mod);
        };
        auto frame = [&](int n) {
            return at(file) && p->paused() && std::abs(p->position() - n / 24.0) < .00001;
        };
        if (!add({file,t1}) || !wait([&]{return at(file);}, "numbered file loaded")) return 90;
        if (!QMetaObject::invokeMethod(w,"setOutput",Q_ARG(QVariant,QVariant(output)))) return 91;
        press(Qt::Key_K);
        if (!wait([&]{return p->paused();}, "paused")) return 92;
        log << "precision eligibility: " << p->precisionError() << Qt::endl;
        p->jump(3.25);
        if (!wait([&]{return frame(78);}, "seek to frame 78")) return 93;
        press(Qt::Key_Period);
        if (!wait([&]{return frame(79);}, "forward exactly one frame")) return 94;
        press(Qt::Key_Comma);
        if (!wait([&]{return frame(78);}, "back exactly one frame")) return 95;
        press(Qt::Key_BracketLeft);
        press(Qt::Key_BracketRight);
        press(Qt::Key_F5);
        if (!check(p->markA()==3.25 && p->markB()==3.25 && !prop("taskCount").toInt(),
                   "equal boundaries cannot submit")) return 96;
        p->jump(4.25);
        if (!wait([&]{return frame(102);}, "seek to B frame 102")) return 97;
        press(Qt::Key_BracketRight);
        if (!check(p->markB()==4.25 && prop("selectedRange").toBool(), "valid A/B markers")) return 98;
        press(Qt::Key_L);
        double previous = 0;
        int wraps = 0;
        if (!wait([&]{
                if (!at(file) || p->paused()) return false;
                const double now = p->position();
                if (previous > 4 && now < 3.55) ++wraps;
                previous = now;
                return p->looping() && wraps >= 2;
            }, "L repeats twice inside A/B")) return 99;
        press(Qt::Key_L);
        press(Qt::Key_K);
        if (!wait([&]{return p->paused() && !p->looping();}, "L disables loop, K pauses")) return 100;
        press(Qt::Key_Right,Qt::ControlModifier);
        if (!wait([&]{return p->getProperty("speed").toDouble()==1.25 && p->playbackSpeed()==1.25;},
                  "speed shortcut reaches mpv")) return 101;
        press(Qt::Key_0,Qt::ControlModifier);
        if (!wait([&]{return p->playbackSpeed()==1;}, "speed reset")) return 102;
        if (!click("speedControl") || !wait([&]{return prop("blocked").toBool();}, "speed popup")) return 103;
        press(Qt::Key_F5);
        if (!check(!prop("taskCount").toInt(),"popup prevents accidental clip")) return 104;
        capture("rates");
        if (!click("speed_1.5") || !wait([&]{return p->playbackSpeed()==1.5;}, "1.5x via menu")) return 105;
        if (!click("volumeControl") || !wait([&]{return std::abs(p->soundLevel()-50)<=2;},
                  "volume slider reaches mpv")) return 106;
        int level = p->soundLevel();
        press(Qt::Key_Minus);
        if (!wait([&]{return p->getProperty("volume").toInt()==level-5;}, "volume -5")) return 107;
        press(Qt::Key_Equal);
        if (!wait([&]{return p->getProperty("volume").toInt()==level;}, "volume +5")) return 108;
        press(Qt::Key_M);
        if (!wait([&]{return p->muted() && p->getProperty("mute").toBool();}, "M mutes mpv")) return 109;
        if (!click("muteControl") || !wait([&]{return !p->muted() && p->soundLevel()==level;},
                  "unmute preserves volume")) return 110;
        press(Qt::Key_M);
        if (!wait([&]{return p->muted();}, "mute for export")) return 111;
        p->jump(3.25);
        if (!wait([&]{return frame(78);}, "preview A")) return 112;
        QTest::qWait(200);
        capture("precision");
        w->resize(860,530);
        QTest::qWait(250);
        capture("compact");
        press(Qt::Key_F);
        if (!wait([&]{return w->visibility()==QWindow::FullScreen;},"fullscreen")) return 113;
        press(Qt::Key_L);
        if (!wait([&]{return p->looping() && !p->busy() && !p->paused();},"fullscreen loop")) return 114;
        press(Qt::Key_F5);
        if (!check(prop("taskCount").toInt()==1, "F5 submits one job")) return 115;
        press(Qt::Key_Down);
        if (!wait([&]{return at(t1) && !p->looping() && p->markA()<0 && p->markB()<0 &&
                             p->muted() && p->playbackSpeed()==1.5;}, "switch resets A/B only")) return 116;
        if (!wait([&]{return prop("pending").toInt()==0 && !prop("saved").toString().isEmpty();},
                  "export completed after switch")) return 117;
        press(Qt::Key_Escape);
        press(Qt::Key_BracketLeft);
        press(Qt::Key_BracketRight,Qt::ControlModifier);
        if (!check(p->markA()>=0 && p->markB()==p->duration(),"Ctrl+] sets end of file")) return 118;
        QTest::qWait(200);
        if (!click("clearSelection") || !check(p->markA()<0 && p->markB()<0, "clear A/B")) return 119;

        // A seek between frames must pick the displayed frame before recording A.
        const auto vfr = dir.filePath("变帧率.mp4");
        if (!add({vfr}) || !wait([&]{return at(vfr);},"open VFR fixture")) return 120;
        press(Qt::Key_K);
        if (!wait([&]{return p->paused();}, "pause VFR")) return 121;
        p->jump(2.11);
        if (!wait([&]{return at(vfr);},"seek between frames")) return 122;
        press(Qt::Key_BracketLeft);
        log << "VFR after seek: " << p->position() << " / " << p->markA() << Qt::endl;
        if (!check(std::abs(p->markA() - 52./24.) < .00001, "mark uses displayed VFR PTS")) return 123;
        press(Qt::Key_Period);
        if (!wait([&]{return at(vfr) && p->paused() && std::abs(p->position()-54./24.)<.00001;},
                  "step follows 12 fps section")) return 124;
        press(Qt::Key_Comma);
        if (!wait([&]{return at(vfr) && p->paused() && std::abs(p->position()-52./24.)<.00001;},
                  "back-step follows VFR PTS")) return 125;
        p->jump(0);
        if (!wait([&]{return at(vfr) && p->position()==0;}, "seek frame zero")) return 126;
        press(Qt::Key_Comma);
        if (!check(p->position()==0 && !p->busy() && p->paused(), "cannot step before frame zero")) return 127;
        // Suppress the restart signal only in this smoke process to exercise the timeout.
        {
            bool timeout=false;
            QObject receiver;
            QObject::connect(p,&Player::problem,&receiver,[&](const QString &msg){timeout=msg.contains("定位超时");});
            p->QObject::setProperty("simulateLostRestart",true);
            p->jump(0.42);
            const bool recovered=QTest::qWaitFor([&]{return timeout && !p->busy();},10000);
            p->QObject::setProperty("simulateLostRestart",false);
            if (!check(recovered && p->displayPosition()==p->position(),"lost seek event releases UI")) return 170;
        }
        p->jump(p->duration()-.01);
        if (!wait([&]{return at(vfr) && p->paused();},"seek final frame")) return 128;
        press(Qt::Key_Period);
        QTest::qWait(350);
        if (!wait([&]{return at(vfr) && p->paused() && p->position() > p->duration()-.2;},
                  "step at EOF remains on current video")) return 129;
        return 0;
    }

    if (phase == "tasks" || phase == "recover" || phase == "waitExit" || phase == "cancelExit") {
        if (phase == "tasks") {
            if (!click("settingsButton") || !wait([&]{return prop("blocked").toBool();},"open preferences")) return 84;
            QTest::qWait(150);
            if (!click("automatic0")) return 85;
            QTest::keyClick(w,Qt::Key_Escape);
            if (!wait([&]{return !prop("blocked").toBool();},"manual mode for decision/recovery tests")) return 86;
        }
        const auto source = dir.filePath("任务素材");
        const auto longFile = source + "/01 样本/01 长间隔.mp4";
        const auto normal = source + "/01 样本/02 常规.mp4";
        const auto other = dir.filePath("新目标");
        const auto part = output + "/01 样本/01 长间隔_";
        const auto shortClip = part + "00-00-03.250_00-00-08.250.mp4";
        const auto longClip = part + "00-00-00.000_00-00-20.000.mp4";
        auto status = [&](int id) {
            QVariant reply;
            QMetaObject::invokeMethod(w, "taskStatus", Q_RETURN_ARG(QVariant,reply), Q_ARG(QVariant,QVariant(id)));
            return reply.toString();
        };
        auto setFolder = [&](const QString &path) {
            return QMetaObject::invokeMethod(w,"setOutput",Q_ARG(QVariant,QVariant(path)));
        };
        auto idle = [&]{return !prop("pending").toInt();};
        auto press = [&](Qt::Key key){QTest::keyClick(w,key);};
        auto button = [&](const char *name) {
            QTest::qWait(100);
            return check(click(name),QString("click ")+name);
        };
        if (phase == "waitExit" || phase == "cancelExit") {
            if (!add({t1}) || !wait([&]{return at(t1);},"load for exit test") || !setFolder(other)) return 82;
            press(Qt::Key_G);
            press(Qt::Key_G);
            if (!check(prop("pending").toInt()==2,"exit with two pending requests")) return 83;
            w->close();
            if (!wait([&]{return prop("closingPrompt").toBool();},"close dialog opened")) return 84;
            if (!button(phase=="waitExit" ? "exitWait" : "exitCancel")) return 85;
            if (!wait([&]{return idle() && !w->isVisible();},"idle before closing")) return 86;
            const auto state=phase=="waitExit" ? "已完成" : "已取消";
            return check(status(1)==state && status(2)==state,"both requests resolved before close") ? 0 : 87;
        }
        if (phase == "recover") {
            if (!wait([&]{return idle() && status(1)=="上次中断" && prop("taskOpen").toBool();},
                      "startup offers interrupted job without auto-running")) return 61;
            capture("recover");
            if (!button("retry_1") || !wait([&]{return status(1)=="待选择";},"retry re-probes boundaries")) return 62;
            if (!button("cancel_1") || !wait([&]{return idle() && status(1)=="已取消";},"discard recovered job")) return 63;
            return 0;
        }
        if (!open(source) || !wait([&]{return at(longFile) && prop("directoryCount").toInt()==2;},
                                    "open long GOP directory")) return 50;
        if (!setFolder(output)) return 51;
        press(Qt::Key_K);
        if (!wait([&]{return p->paused();},"pause with K")) return 52;
        p->jump(5.25);
        if (!wait([&]{return at(longFile) && std::abs(p->position()-5.25)<0.06;},"seek long GOP")) return 53;
        press(Qt::Key_G);
        if (!wait([&]{return status(1)=="待选择" && prop("taskOpen").toBool() && !QFileInfo::exists(longClip);},
                  "long GOP awaits decision before writing")) return 54;
        QTest::qWait(220);
        capture("decision");
        press(Qt::Key_F4);
        if (!wait([&]{return status(2)=="已完成" && at(longFile) && prop("pending").toInt()==1 &&
            QFileInfo(output+"/01 样本/01 长间隔.mp4").size()==QFileInfo(longFile).size();},
            "F4 copy can pass a waiting decision")) return 55;
        if (!setFolder(other) || !button("short_1") || !wait([&]{return idle() && status(1)=="已完成" &&
            QFileInfo::exists(shortClip);},"short encode in frozen original folder")) return 56;
        if (!setFolder(output)) return 57;
        press(Qt::Key_G);
        if (!wait([&]{return status(3)=="待选择";},"second long GOP prompt")) return 58;
        if (!button("long_3") || !wait([&]{return idle() && status(3)=="已完成" &&
             QFileInfo::exists(longClip);},"confirmed expanded stream copy")) return 59;
        capture("finished");
        press(Qt::Key_T);
        if (!check(!prop("taskOpen").toBool(),"T hides tasks")) return 60;
        press(Qt::Key_Space);
        if (!wait([&]{return at(normal) && status(4)=="已完成" &&
            QFileInfo::exists(output+"/01 样本/01 长间隔-2.mp4");},"space copies, advances and avoids overwrite")) return 64;
        press(Qt::Key_T);
        if (!button("clearTasks") || !check(prop("taskCount").toInt()==0 && QFileInfo::exists(shortClip),
            "clear history keeps saved files")) return 65;
        press(Qt::Key_G);
        press(Qt::Key_G);
        if (!check(prop("pending").toInt()==2,"consecutive requests queued")) return 66;
        if (!button("cancel_6") || !wait([&]{return status(6)=="已取消";},"cancel queued request")) return 67;
        if (!button("cancel_5") || !wait([&]{return idle() && status(5)=="已取消";},"cancel running request")) return 68;
        if (!button("retry_6") || !wait([&]{return idle() && status(6)=="已完成";},"retry cancelled request")) return 69;
        if (!setFolder(dir.filePath("missing-output"))) return 70;
        press(Qt::Key_F4);
        if (!wait([&]{return status(7)=="失败";},"missing output becomes actionable failure")) return 71;
        if (!setFolder(output) || !button("clearTasks")) return 72;
        if (!add({t1}) || !wait([&]{return at(t1);},"temporary source for copy")) return 73;
        press(Qt::Key_F4);
        if (!wait([&]{return status(8)=="已完成" && QFileInfo::exists(output+"/同名.mp4");},
                  "temporary copy goes to target root")) return 74;
        QTest::keyClick(w,Qt::Key_1,Qt::ControlModifier);
        if (!wait([&]{return at(normal);},"back to directory")) return 75;
        press(Qt::Key_Up);
        if (!wait([&]{return at(longFile);},"back to long GOP")) return 76;
        press(Qt::Key_G);
        if (!wait([&]{return status(9)=="待选择";},"leave one directory task unresolved")) return 77;
        w->close();
        if (!wait([&]{return prop("closingPrompt").toBool();},"close prompts for unfinished work")) return 78;
        capture("exit");
        if (!button("exitReturn") || !wait([&]{return !prop("closingPrompt").toBool();},"return from close prompt")) return 79;
        // Only the smoke script launches and terminates this isolated process.
        QTest::qWait(350);
        QFile marker(dir.filePath("ready-to-interrupt"));
        if (!marker.open(QIODevice::WriteOnly | QIODevice::NewOnly)) return 80;
        marker.close();
        QTest::qWait(5000);
        return 81;
    }
    if (phase == "missing") {
        QTest::qWait(100);
        capture("missing");
        if (!wait([&] { return !prop("scanning").toBool() && !prop("scanError").toString().isEmpty()
            && !prop("directoryCount").toInt() && !prop("media").toBool() &&
            prop("folder").toString().endsWith("/Clips"); }, "missing source falls back to Clips")) return 5;
        if (!open(dir.filePath("空目录")) || !wait([&] { return !prop("scanning").toBool() &&
            prop("scanError").toString().isEmpty() && !prop("directoryCount").toInt(); },
            "empty replacement root")) return 6;
        return 0;
    }
    if (phase == "many") {
        const auto many = dir.filePath("多批次");
        if (!wait([&] {return at(many + "/000.mp4") && !prop("scanning").toBool()
            && prop("directoryCount").toInt()==130;}, "directory argument and three batches")) return 40;
        QTest::keyClick(w, Qt::Key_Up);
        if (!wait([&] {return at(many + "/129.mp4") && prop("index").toInt()==129;},
                  "previous wraps to the last batch")) return 41;
        QTest::keyClick(w, Qt::Key_K);
        if (!wait([&] {return p->paused();}, "pause final row")) return 42;
        p->jump(4.5);
        if (!wait([&] {return !p->busy() && std::abs(p->position()-4.5)<0.06;},
                  "seek on last batch")) return 43;
        if (!open(root) || !wait([&] {return at(second) && p->paused() &&
            std::abs(p->position()-6.25)<0.06;}, "per-directory history")) return 44;
        if (!open(many) || !wait([&] {return at(many + "/129.mp4") && p->paused() &&
            std::abs(p->position()-4.5)<0.06;}, "restore item from last batch")) return 45;
        QTest::qWait(180);
        capture("many");
        if (!open(root) || !wait([&] {return at(second);}, "return to first root")) return 46;
        return 0;
    }
    if (phase == "removed") {
        if (!wait([&] { return at(first) && prop("directoryCount").toInt()==1; },
                  "missing entry falls back to remaining file")) return 7;
        return 0;
    }
    if (phase == "resume" || phase == "mac-resume") {
        if (!wait([&] { return at(second) && p->paused() && std::abs(p->position()-6.25)<0.06; },
                  "restore exact entry, pause and time")) return 8;
        if (!check(prop("temporaryCount").toInt()==0 && !prop("isTemporary").toBool()
            && prop("mode").toInt()==1 && prop("folder").toString()==output,
            "restore mode and output, exclude temporary files")) return 9;
#ifdef Q_OS_MACOS
        if (phase == "mac-resume") {
            if (!wait([&]{return previewIs(100,true,1.5);}, "restored directory preview controls")) return 141;
            QProcess other;
            other.start("/usr/bin/open", {"-n", "-g", "-W", QCoreApplication::applicationDirPath()+"/../..",
                        "--env", "FRAMEDECK_SMOKE_DIR="+dir.absolutePath(),
                        "--env", "FRAMEDECK_LIBRARY_TEST=mac-locked"});
            if (!check(other.waitForFinished(15000) && other.exitCode()==0, "second instance exited")) return 219;
        }
#endif
        QTest::qWait(160);
        capture("resumed");
        if (!click("refreshButton") || !wait([&] {return at(second) && p->paused() &&
            std::abs(p->position()-6.25)<0.06;}, "refresh keeps current position")) return 10;
        return 0;
    }
    if (phase == "command") {
        if (!wait([&] { return at(t2) && prop("temporaryCount").toInt()==1 &&
            prop("directoryCount").toInt()==2; }, "command-line files take priority")) return 11;
        QTest::keyClick(w,Qt::Key_1,Qt::ControlModifier);
        if (!wait([&] { return at(second) && p->paused() && std::abs(p->position()-6.25)<0.06; },
                  "background restore did not hijack command-line selection")) return 12;
        return 0;
    }

    if (!open(dir.filePath("过期结果")) || !open(root)) return 13;
    if (!wait([&] { return at(first) && !prop("scanning").toBool() &&
        prop("directoryCount").toInt()==2 && prop("mode").toInt()==0; },
        "ignore stale scans, hidden items, and empty files")) return 14;
    QTest::qWait(180);
    capture("directory");
    QTest::keyClick(w,Qt::Key_B,Qt::ControlModifier);
    if (!check(!prop("sidebar").toBool(),"collapse sidebar")) return 15;
    QTest::keyClick(w,Qt::Key_B,Qt::ControlModifier);
    p->jump(p->duration()-0.45);
    if (!wait([&] {return at(first) && p->position() < 2.0 && !p->paused();},
              "single loop at EOF")) return 16;
    if (!click("modeControl")) return 17;
    p->jump(p->duration()-0.45);
    if (!wait([&] {return at(second) && !p->paused() && prop("mode").toInt()==1;},
              "list advances at EOF")) return 18;
    for (int i=0; i<4; ++i) {
        QTest::keyClick(w,Qt::Key_K);
        if (!wait([&] {return p->paused();}, "pause immediately after EOF advance")) return 32;
        QTest::keyClick(w,Qt::Key_K);
        if (!wait([&] {return !p->paused();}, "resume after EOF advance")) return 33;
        p->jump(p->duration()-0.35);
        if (!wait([&] { return at(i%2 ? second : first) && !p->paused(); },
                  "advance and wrap around")) return 34;
    }
    QTest::keyClick(w,Qt::Key_K);
    if (!wait([&] {return p->paused();}, "directory pause")) return 19;
    p->jump(6.25);
    if (!wait([&] {return at(second) && std::abs(p->position()-6.25)<0.06;}, "seek second item")) return 20;
    if (!QMetaObject::invokeMethod(w,"setOutput",Q_ARG(QVariant, QVariant(output)))) return 21;
    if (!add({t1,dir.filePath(".ignore.mp4"),t2}) ||
        !wait([&] { return at(t1) && prop("temporaryCount").toInt()==2 && prop("mode").toInt()==1; },
              "append temporary batch, play first accepted")) return 22;
    if (!click("modeControl")) return 24;
    p->jump(p->duration()-0.35);
    if (!wait([&] {return at(t2) && prop("mode").toInt()==2 && prop("index").toInt()==1;},
              "random mode avoids immediate repeat")) return 37;
    if (!add({t2}) || !wait([&] {return at(t2) && prop("temporaryCount").toInt()==3 &&
        prop("index").toInt()==2;}, "repeated import remains distinct")) return 23;
    QTest::keyClick(w,Qt::Key_Space);
    if (!wait([&] {return p->paused();}, "temporary pause")) return 25;
    p->jump(3.25);
    if (!wait([&] {return at(t2) && std::abs(p->position()-3.25)<0.06;}, "seek temporary item")) return 26;
    capture("temporary");
    if (!click("directoryTab") || !wait([&] {return at(second) && p->paused() &&
        std::abs(p->position()-6.25)<0.06 && prop("mode").toInt()==1;},
        "directory state independent")) return 27;
    if (!click("tempTab") || !wait([&] { return at(t2) && p->paused() &&
        std::abs(p->position()-3.25)<0.06 && prop("mode").toInt()==2; },
        "temporary state independent")) return 28;
    auto *view = w->findChild<QQuickItem *>("entries");
    if (!view) return 35;
    QTest::qWait(80);
    QTest::mouseClick(w, Qt::LeftButton, Qt::NoModifier,
                      view->mapToScene(QPointF(view->width()-30, 30)).toPoint());
    if (!wait([&] {return prop("temporaryCount").toInt()==2 && prop("index").toInt()==1 &&
        at(t2) && p->paused() && std::abs(p->position()-3.25)<0.06 && QFileInfo::exists(t1);},
        "remove an earlier row without changing playback or deleting files")) return 36;
    QTest::keyClick(w,Qt::Key_G);
    if (!check(prop("pending").toInt()==1, "queue quick clip")) return 29;
    if (!click("clearTemporary") || !wait([&]{return !prop("temporaryCount").toInt() &&
        p->source().isEmpty() && !prop("pending").toInt() &&
        QFileInfo::exists(prop("saved").toString()) && QFileInfo::exists(t1) && QFileInfo::exists(t2);},
        "list clear keeps source and submitted job")) return 30;
    if (!add({t1}) || !QMetaObject::invokeMethod(w, "clearTemporary") ||
        !add({t2}) || !QMetaObject::invokeMethod(w, "switchList", Q_ARG(QVariant,QVariant(false))))
        return 38;
    if (!wait([&] {return at(second) && p->paused() && prop("temporaryCount").toInt()==1;},
              "late drops respect clear and subsequent directory selection")) return 39;
    QTest::keyClick(w,Qt::Key_2,Qt::ControlModifier);
    if (!wait([&] { return at(t2); }, "exit from temporary list")) return 31;
    return 0;
}
