#include "player.h"
#include <framedeck_bridge/src/lib.cxxqt.h>
#include <framedeck_bridge/src/library.cxxqt.h>
#include <QDir>
#include <QFile>
#include <QTemporaryFile>
#include <QLockFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#include "waveform.h"
#ifdef Q_OS_MACOS
#include "mac.h"
#include "updates.h"
#include <QStandardPaths>
#include <QSurfaceFormat>
#else
#include "updates_win.h"
void installPreviews(QQmlEngine &engine);
#endif
#include <cstring>

int decodeFragment(const QStringList &args);

#ifdef FRAMEDECK_SMOKE
void runSmoke(QQuickWindow *window, const QString &folder);
#endif

namespace {
bool prepareData(const QDir &dir, QLockFile &lock) {
    if (!dir.isAbsolute() || !dir.mkpath(".") || !lock.tryLock(0)) return false;
    // Opening a directory for reading says nothing about atomic settings updates
    // or creation of an SQLite journal on a removable volume.
    QTemporaryFile probe(dir.filePath(".write-XXXXXX"));
    if (!probe.open() || probe.write("ok") != 2 || !probe.flush()) return false;
    for (const auto &name : {"preferences.ini", "library.sqlite3"}) {
        QFile existing(dir.filePath(name));
        if (existing.exists() && !existing.open(QIODevice::ReadWrite | QIODevice::ExistingOnly))
            return false;
    }
    return true;
}
}

int main(int argc, char *argv[]) {
    // Do not populate the host's Qt/QML caches or inherit a different QML import tree.
    qunsetenv("QML_FORCE_DISK_CACHE");
    qputenv("QML_DISABLE_DISK_CACHE", "1");
    qputenv("QT_DISABLE_SHADER_DISK_CACHE", "1");
    qputenv("QSG_RHI_DISABLE_DISK_CACHE", "1");
    for (auto key : {"QML_IMPORT_PATH", "QML2_IMPORT_PATH", "QT_PLUGIN_PATH"})
        qunsetenv(key);
    if (argc > 1 && std::strcmp(argv[1], "--decode-fragment") == 0) {
        QCoreApplication worker(argc, argv);
        return decodeFragment(worker.arguments());
    }
#ifdef FRAMEDECK_SMOKE
    if (qEnvironmentVariable("FRAMEDECK_LIBRARY_TEST").endsWith("-pref-write"))
        QCoreApplication::setAttribute(Qt::AA_DontUseNativeDialogs);
#endif
#ifdef Q_OS_MACOS
    // The macOS default is legacy OpenGL 2.1. MpvQt renders into Qt's FBO.
    auto format = QSurfaceFormat::defaultFormat();
    format.setVersion(4, 1);
    format.setProfile(QSurfaceFormat::CoreProfile);
    QSurfaceFormat::setDefaultFormat(format);
    MacApplication app(argc, argv);
#else
    QGuiApplication app(argc, argv);
#endif
    app.setApplicationName("FrameDeck");
    app.setApplicationVersion(FRAMEDECK_VERSION);
    app.setOrganizationName("FrameDeck");
    QQuickStyle::setStyle("Basic");
    QQuickWindow::setGraphicsApi(QSGRendererInterface::OpenGL);
    qmlRegisterType<Player>("Deck", 1, 0, "VideoSurface");
    QStringList input;
    QString directory;
    const QDir package(app.applicationDirPath());
    const QString tools = package.filePath("Tools");
    use_media_tools(tools);
    QStringList missing;
#ifdef Q_OS_MACOS
    const QFileInfo monitor(package.filePath("FrameDeckWatch"));
    if (!monitor.isFile() || !monitor.isExecutable()) missing.append("FrameDeckWatch");
#endif
    for (QString name : {QStringLiteral("ffmpeg"), QStringLiteral("ffprobe")}) {
#ifdef Q_OS_WIN
        name += ".exe";
#endif
        const QFileInfo tool(QDir(tools).filePath(name));
        if (!tool.isFile() || !tool.isExecutable()) missing.append(name);
    }
    QString data = QDir::fromNativeSeparators(qEnvironmentVariable("FRAMEDECK_DATA_DIR"));
#ifdef Q_OS_MACOS
    if (!QDir::isAbsolutePath(data))
        data = QDir(QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation)).filePath("FrameDeck");
#else
    if (!QDir::isAbsolutePath(data)) data = package.filePath("Data");
#endif
#ifdef FRAMEDECK_SMOKE
    const QString folder = qEnvironmentVariable("FRAMEDECK_SMOKE_DIR");
    if (!folder.isEmpty()) data = folder;
#endif
    const QDir storage(data);
    QLockFile lock(storage.filePath(".session.lock"));
    lock.setStaleLockTime(0);
    const bool persistent = prepareData(storage, lock);
    if (!persistent && lock.isLocked()) lock.unlock();
#ifdef Q_OS_MACOS
    const QString base;
#else
    const QString base = persistent && storage == QDir(package.filePath("Data"))
        ? package.absolutePath() : QString();
#endif
    ClipQueue queue;
    Library library;
    Waveform audioEnvelope;
#ifdef Q_OS_MACOS
    MacUpdates updates(persistent ? storage.filePath("preferences.ini") : QString());
#else
    WindowsUpdates updates(persistent ? storage.filePath("preferences.ini") : QString());
#endif
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("audioEnvelope", &audioEnvelope);
    engine.rootContext()->setContextProperty("updateService", &updates);
    installPreviews(engine);
#ifdef Q_OS_MACOS
    engine.rootContext()->setContextProperty("demoClip",
        QDir::cleanPath(package.absoluteFilePath("../Resources/暮光航线.mp4")));
#else
    engine.rootContext()->setContextProperty("demoClip", package.filePath("Tools/FrameDeck-demo.mp4"));
#endif
    for (const auto &arg : app.arguments().mid(1)) {
        QFileInfo file(arg);
        if (file.isFile()) input.append(file.absoluteFilePath());
        else if (file.isDir() && directory.isEmpty()) directory = file.absoluteFilePath();
    }
    engine.rootContext()->setContextProperty("defaultClips", Player::defaultClips());
    engine.rootContext()->setContextProperty("initialDirectory", directory);
    engine.rootContext()->setContextProperty("persistentData", persistent);
    engine.rootContext()->setContextProperty("dataDirectory", storage.absolutePath());
    engine.rootContext()->setContextProperty("portableBase", base);
    engine.rootContext()->setContextProperty("missingTools", missing.join("、"));
    engine.rootContext()->setContextProperty("settingsPath", QUrl::fromLocalFile(storage.filePath("preferences.ini")));
    engine.rootContext()->setContextProperty("databaseFile", persistent ? storage.filePath("library.sqlite3") : QString(":memory:"));
    engine.rootContext()->setContextProperty("library", &library);
    engine.rootContext()->setContextProperty("initialVideos", input);
    engine.rootContext()->setContextProperty("exports", &queue);
    engine.load(QUrl("qrc:/Main.qml"));
    if (engine.rootObjects().isEmpty()) return 1;
    auto *player = engine.rootObjects().first()->findChild<Player *>("player");
    if (!player) return 2;
#ifdef Q_OS_MACOS
    app.attach(qobject_cast<QQuickWindow *>(engine.rootObjects().first()));
#endif
    updates.attach(engine.rootObjects().first());
    QObject::connect(&app, &QCoreApplication::aboutToQuit, &engine, [&engine] {
        QMetaObject::invokeMethod(engine.rootObjects().first(), "checkpoint");
    });
    QObject::connect(&app, &QCoreApplication::aboutToQuit, player, &Player::shutdown);
#ifdef FRAMEDECK_SMOKE
    if (!folder.isEmpty())
        runSmoke(qobject_cast<QQuickWindow *>(engine.rootObjects().first()), folder);
#endif
    const int status = app.exec();
    library.finish();
    return status;
}
