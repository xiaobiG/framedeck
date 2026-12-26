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
#include <cstring>

int decodeFragment(const QStringList &args);

#ifdef FRAMEDECK_SMOKE
void runSmoke(QQuickWindow *window, const QString &folder);
#endif

namespace {
bool prepareData(const QDir &dir, QLockFile &lock) {
    if (!dir.mkpath(".") || !lock.tryLock(0)) return false;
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
    QGuiApplication app(argc, argv);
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
    for (auto name : {"ffmpeg.exe", "ffprobe.exe"})
        if (!QFileInfo(QDir(tools).filePath(name)).isFile()) missing.append(name);
    QString data = QDir::fromNativeSeparators(qEnvironmentVariable("FRAMEDECK_DATA_DIR"));
    if (!QDir::isAbsolutePath(data)) data = package.filePath("Data");
#ifdef FRAMEDECK_SMOKE
    const QString folder = qEnvironmentVariable("FRAMEDECK_SMOKE_DIR");
    if (!folder.isEmpty()) data = folder;
#endif
    const QDir storage(data);
    QLockFile lock(storage.filePath(".session.lock"));
    lock.setStaleLockTime(0);
    const bool persistent = prepareData(storage, lock);
    if (!persistent && lock.isLocked()) lock.unlock();
    const QString base = persistent && storage == QDir(package.filePath("Data"))
        ? package.absolutePath() : QString();
    ClipQueue queue;
    Library library;
    QQmlApplicationEngine engine;
    for (const auto &arg : app.arguments().mid(1)) {
        QFileInfo file(arg);
        if (file.isFile()) input.append(file.absoluteFilePath());
        else if (file.isDir() && directory.isEmpty()) directory = file.absoluteFilePath();
    }
    engine.rootContext()->setContextProperty("defaultClips", package.filePath("Clips"));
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
