// Keep process supervision independent of Qt Quick, libmpv and the renderer.
#include <QCoreApplication>
#include <QDir>
#include <QProcess>
#include <QSocketNotifier>
#include <cstdio>
#include <sys/stat.h>
#include <unistd.h>

// Rust owns the write end of stdin. EOF also arrives if the GUI crashes.
// Forward the actual media process's stdout/stderr to the existing readers.
int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    const auto args = app.arguments();
    const auto name = args.value(1);
    const QDir bin(app.applicationDirPath());
    QString exe;
    if (name == "ffmpeg" || name == "ffprobe")
        exe = bin.filePath("Tools/" + name);
    else if (name == "FrameDeck" && args.value(2) == "--decode-fragment")
        exe = bin.filePath("FrameDeck");
    else return 2;
    struct stat input{};
    if (fstat(STDIN_FILENO, &input) || !S_ISFIFO(input.st_mode)) return 2;
    QProcess worker;
    worker.setProcessChannelMode(QProcess::ForwardedChannels);
    worker.setStandardInputFile(QProcess::nullDevice());
    QSocketNotifier parent(STDIN_FILENO, QSocketNotifier::Read);
    QObject::connect(&parent, &QSocketNotifier::activated, &app, [&] {
        parent.setEnabled(false);
        worker.kill();
    });
    QObject::connect(&worker, &QProcess::finished, &app, &QCoreApplication::quit);
    worker.start(exe, args.mid(2));
    if (!worker.waitForStarted()) {
        std::fprintf(stderr, "FrameDeck: missing tool %s\n", qPrintable(name));
        return 127;
    }
    if (worker.state() != QProcess::NotRunning) app.exec();
    return worker.exitStatus() == QProcess::NormalExit ? worker.exitCode() : 1;
}
