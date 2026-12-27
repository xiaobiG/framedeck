// Independent libmpv decoder for short recovery jobs. No player window,
// user configuration, scripts, playlist traversal or external tracks.
#include <mpv/client.h>
#include <QDir>
#include <QFileInfo>
#include <QStringList>
#include <memory>

int decodeFragment(const QStringList &args) {
    if (args.size() != 6) return 2;
    const QFileInfo file(args.at(2)), folder(args.at(3));
    const QDir dir(folder.absoluteFilePath());
    const auto out = dir.filePath("decoded.mkv");
    bool okA = false, okB = false;
    const auto a = args.at(4).toLongLong(&okA);
    const auto b = args.at(5).toLongLong(&okB);
    if (!okA || !okB || a < 0 || b <= a || b - a > 30000000 ||
        !file.isAbsolute() || !file.isFile() || !folder.isAbsolute() ||
        !folder.isDir() || folder.isSymLink() || folder.isJunction() ||
        !folder.fileName().startsWith(".framedeck-mpv-") ||
        !dir.isEmpty(QDir::AllEntries | QDir::Hidden | QDir::System | QDir::NoDotAndDotDot))
        return 2;

    std::unique_ptr<mpv_handle, decltype(&mpv_terminate_destroy)> mpv(mpv_create(), mpv_terminate_destroy);
    if (!mpv) return 3;
    const auto set = [&](const char *key, const QByteArray &value) {
        return mpv_set_option_string(mpv.get(), key, value.constData()) >= 0;
    };
    for (auto key : {"config", "terminal", "autoload-files", "load-unsafe-playlists",
                     "audio-file-auto", "sub-auto", "resume-playback", "hwdec", "audio", "sub"})
        if (!set(key, "no")) return 4;
    // libmpv omits these options when the corresponding scripting engines
    // are compiled out. If supported, they must be disabled successfully.
    for (auto key : {"load-scripts", "ytdl"}) {
        const int result = mpv_set_option_string(mpv.get(), key, "no");
        if (result < 0 && result != MPV_ERROR_OPTION_NOT_FOUND) return 4;
    }
    if (!set("o", out.toUtf8()) || !set("of", "matroska") || !set("ovc", "ffv1") ||
        !set("start", QByteArray::number(a / 1e6, 'f', 6)) ||
        !set("end", QByteArray::number(b / 1e6, 'f', 6)) ||
        mpv_initialize(mpv.get()) < 0) return 5;
    const auto path = file.absoluteFilePath().toUtf8();
    const char *load[] = {"loadfile", path.constData(), nullptr};
    if (mpv_command(mpv.get(), load) < 0) return 6;
    for (;;) {
        const auto *event = mpv_wait_event(mpv.get(), -1);
        if (event->event_id == MPV_EVENT_SHUTDOWN) return 7;
        if (event->event_id == MPV_EVENT_END_FILE) {
            const auto *end = static_cast<const mpv_event_end_file *>(event->data);
            return end && end->reason == MPV_END_FILE_REASON_EOF ? 0 : 8;
        }
    }
}
