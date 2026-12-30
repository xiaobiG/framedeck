#include "player.h"
#include <QDesktopServices>
#include <QDir>
#include <QCoreApplication>
#include <QFileInfo>
#include <QStandardPaths>
#include <QTimer>
#include <cmath>

namespace {
bool isCurrent(Player *player) {
    const auto actual = QDir::fromNativeSeparators(player->getProperty("path").toString());
    return !actual.isEmpty() && actual == QDir::fromNativeSeparators(player->source());
}
}

Player::Player() {
    setProperty("hwdec", "auto-safe");
#ifdef FRAMEDECK_SMOKE
    if (qEnvironmentVariable("FRAMEDECK_PLAYBACK_MODE") == "software")
        setProperty("hwdec", "no");
#endif
    setProperty("keep-open", "yes");
    setProperty("osd-level", 0);
    setProperty("sub-auto", "no");
    setProperty("audio-file-auto", "no");
    // Opening one file does not grant access to its siblings. Even with
    // subtitles and external audio off, mpv otherwise searches for cover art.
    setProperty("autoload-files", "no");
    setProperty("ytdl", "no");
    setProperty("save-position-on-quit", "no");
    setProperty("cache-on-disk", "no");
    setProperty("write-filename-in-watch-later-config", "no");
    setProperty("load-unsafe-playlists", "no");
    setProperty("hr-seek", "yes");
    setProperty("volume-max", 100);
    observeProperty("speed", MPV_FORMAT_DOUBLE);
    observeProperty("volume", MPV_FORMAT_DOUBLE);
    observeProperty("mute", MPV_FORMAT_FLAG);
    observeProperty("time-pos", MPV_FORMAT_DOUBLE);
    observeProperty("pause", MPV_FORMAT_FLAG);
    observeProperty("eof-reached", MPV_FORMAT_FLAG);
    observeProperty("hwdec-current", MPV_FORMAT_STRING);
    observeProperty("frame-drop-count", MPV_FORMAT_INT64);
    observeProperty("decoder-frame-drop-count", MPV_FORMAT_INT64);

    auto *ctrl = mpvController();
    connect(this, &MpvAbstractItem::ready, this, [this] {
        if (!m_ready) {
            m_ready = true;
            emit initialized();
        }
    }, Qt::QueuedConnection);
    connect(ctrl, &MpvController::propertyChanged, this, &Player::observe);
    connect(ctrl, &MpvController::fileLoaded, this, [this] {
        if (m_loading && isCurrent(this))
            m_loaded = true;
    });
    connect(ctrl, &MpvController::seek, this, [this] {
        if (m_inflight >= 0 && m_loaded && isCurrent(this)) m_seekStarted = true;
    });
    connect(ctrl, &MpvController::playbackRestart, this, &Player::completed);
    connect(ctrl, &MpvController::endFile, this, [this](const QString &reason) {
        if (reason == "error" && getProperty("idle-active").toBool())
            fail("无法播放此视频，请检查文件和编码");
    });
}

void Player::observe(const QString &key, const QVariant &value) {
    if (!value.isValid()) return;
    if (key == "speed" || key == "volume" || key == "mute") {
        if (key == "speed") m_speed = value.toDouble();
        if (key == "volume") m_volume = qRound(value.toDouble());
        if (key == "mute") m_muted = value.toBool();
        emit controlsChanged();
        return;
    }
    if (m_path.isEmpty()) return;
    // Manual edits can reach EOF even before mpv reports that it paused.
    // Suppress playlist advancement until the user requests playback again.
    if (m_holdEnd && key == "eof-reached" && value.toBool() && m_loaded
        && isCurrent(this) && getProperty("eof-reached").toBool()) {
        setProperty("pause", true);
        completed();
        return;
    }
    // A forward frame-step usually completes without playbackRestart.
    if (m_stepping && (key == "time-pos" || key == "pause")
        && getProperty("pause").toBool() && getProperty("time-pos").toDouble() != m_position) {
        completed();
        return;
    }
    if (key == "eof-reached" && value.toBool() && m_loaded && !busy() && isCurrent(this)
        && getProperty("eof-reached").toBool()) {
        if (m_looping) {
            jump(m_a);
            m_holdEnd = false;
            setProperty("pause", false);
        } else {
            emit reachedEnd();
        }
        return;
    }
    if (key == "pause") m_paused = value.toBool();
    else if (key == "time-pos" && !busy()) m_position = value.toDouble();
    else if (key == "hwdec-current") m_decoder = value.toString();
    else if (key == "frame-drop-count") m_drops = value.toInt();
    else if (key == "decoder-frame-drop-count") m_decoderDrops = value.toInt();
    else return;
    emit changed();
}

QString Player::localPath(const QUrl &url) const {
    return url.isLocalFile() ? QDir::fromNativeSeparators(url.toLocalFile()) : QString();
}

QUrl Player::folderUrl(const QString &path) const {
    return isDirectory(path) ? QUrl::fromLocalFile(path) : QUrl();
}

bool Player::isDirectory(const QString &path) const {
    return QDir::isAbsolutePath(path) && QFileInfo(path).isDir();
}

QString Player::name() const { return QFileInfo(m_path).fileName(); }

QString Player::previewKey(const QString &path) {
#ifdef Q_OS_WIN
    return QString::fromLatin1(path.toUtf8().toHex());
#else
    return QString::fromLatin1(QFile::encodeName(path).toHex());
#endif
}

bool Player::showFolder(const QString &path) const {
    return !path.isEmpty() && QDesktopServices::openUrl(QUrl::fromLocalFile(path));
}

void Player::clear() {
    m_precisionError.clear();
    resetSelection();
    resetSeek();
    ++m_generation;
    if (!m_path.isEmpty()) command({"stop"});
    m_path.clear();
    m_decoder.clear();
    m_duration = m_position = 0;
    m_loading = m_seeking = m_loaded = false;
    emit changed();
}

void Player::open(const QString &path, double start, bool paused) {
    if (!m_ready || path.isEmpty()) return;
    m_precisionError.clear();
    resetSelection();
    resetSeek();
    m_holdEnd = paused;
    m_path = path;
    m_loading = true;
    m_seeking = m_loaded = false;
    m_duration = m_position = 0;
    m_drops = m_decoderDrops = 0;
    m_decoder.clear();
    emit changed();
    const auto generation = ++m_generation;
    // Per-file options avoid playing the first audio frames before a paused resume.
    const auto opts = QString("start=%1,pause=%2")
        .arg(QString::number(qMax(0.0, start), 'f', 3), paused ? "yes" : "no");
    command({"loadfile", m_path, "replace", "-1", opts});
    QTimer::singleShot(15000, this, [this, generation] {
        if (generation == m_generation && m_loading)
            fail("视频加载超时，请重试或更换文件");
    });
}

void Player::fail(const QString &description) {
    m_precisionError.clear();
    resetSelection();
    resetSeek();
    m_loading = m_seeking = m_loaded = false;
    m_path.clear();
    m_duration = m_position = 0;
    emit changed();
    emit problem(description);
}

void Player::completed() {
    // Ignore stale restart events when navigating or superseding a seek.
    if (!m_loaded || !isCurrent(this) || getProperty("seeking").toBool())
        return;
#ifdef FRAMEDECK_SMOKE
    if (m_inflight >= 0 && QObject::property("simulateLostRestart").toBool()) return;
#endif
    if (m_inflight >= 0 && !m_seekStarted) return;
    if (m_target >= 0 && m_target != m_inflight) {
        sendSeek();
        return;
    }
    m_target = m_inflight = -1;
    if (m_loading) {
        const auto w = getProperty("width").toInt();
        const auto h = getProperty("height").toInt();
        const auto codec = getProperty("video-format").toString().toUpper();
        const auto fps = getProperty("container-fps").toDouble();
        const auto gamma = getProperty("video-params/gamma").toString();
        m_videoInfo = w && h ? QString("%1 × %2   ·   %3").arg(w).arg(h).arg(codec) : QString();
        if (fps > 0) m_videoInfo += QString("   ·   %1 fps").arg(fps, 0, 'g', 5);
        if (gamma == "pq" || gamma == "hlg") m_videoInfo += "   ·   HDR " + gamma.toUpper();
        const auto tracks = exportTracks();
        m_audioStream = tracks.value("audio").toList().value(tracks.value("selected").toInt())
                            .toMap().value("stream", -1).toInt();
        emit videoInfoChanged();
        m_precisionError = checkPrecision();
        emit selectionChanged();
    }
    m_duration = getProperty("duration").toDouble();
    bool hasPosition = false;
    m_position = getProperty("time-pos").toDouble(&hasPosition);
    m_paused = getProperty("pause").toBool();
    m_decoder = getProperty("hwdec-current").toString();
    m_loading = m_seeking = m_stepping = false;
    if (m_moving != Moving::None) {
        // A seek into a frame may resolve to a different time, especially
        // with VFR. Validate the displayed frame again before committing.
        const bool end = m_moving == Moving::B;
        m_moving = Moving::None;
        if (hasPosition && m_paused && std::isfinite(m_position) && m_position >= 0 &&
            m_position <= m_duration && (end ? m_position > m_a :
                m_position < m_duration && (m_b < 0 || m_position < m_b))) {
            (end ? m_b : m_a) = m_position;
            emit selectionChanged();
        } else {
            emit problem("未找到有效的边界帧，已保留原标记");
        }
    }
    emit changed();
}

void Player::jump(double seconds) {
    if (m_loading || m_duration <= 0 || !std::isfinite(seconds)) return;
    m_moving = Moving::None;
    const auto target = qBound(0.0, seconds, qMax(0.0, m_duration - 0.001));
    if (m_looping && (target < m_a || target >= m_b)) stopLoop();
    m_target = target;
    if (m_seeking) {
        emit changed();
        return;
    }
    sendSeek();
}

void Player::resetSeek(bool fileChanged) {
    m_moving = Moving::None;
    ++m_seekId;
    m_target = m_inflight = -1;
    m_seekStarted = m_seeking = m_stepping = false;
    if (!fileChanged) return;
    m_audioStream = -1;
    m_videoInfo.clear();
    emit videoInfoChanged();
    emit fileReset();
}

void Player::sendSeek() {
    m_stepping = m_seekStarted = false;
    m_inflight = m_target;
    m_holdEnd = getProperty("pause").toBool();
    beginSeek();
    command({"seek", QString::number(m_inflight, 'f', 6), "absolute+exact"});
}

void Player::beginSeek() {
    m_seeking = true;
    emit changed();
    const auto generation = ++m_seekId;
    // A lost restart event must release frame actions, without committing the target.
    QTimer::singleShot(8000, this, [this, generation] {
        if (generation != m_seekId || !m_seeking) return;
        resetSeek(false);
        if (isCurrent(this)) {
            m_position = getProperty("time-pos").toDouble();
            m_paused = getProperty("pause").toBool();
        }
        emit changed();
        emit problem("定位超时，请重新选择播放位置");
    });
}

void Player::step(bool forward) {
    if (!m_loaded || busy() || !isCurrent(this)) return;
    stopLoop();
    m_holdEnd = true;
    setProperty("pause", true);
    if ((!forward && m_position <= 0) || (forward && getProperty("eof-reached").toBool())) return;
    m_stepping = true;
    beginSeek();
    command({forward ? "frame-step" : "frame-back-step"});
}

void Player::restorePreview(int volume, bool mute, double speed) {
    // All of these and loadfile use the same ordered mpv command queue.
    // Initial mpv observations are for display only, never preference writes.
    setProperty("mute", mute);
    setProperty("volume", qBound(0, volume, 100));
    setProperty("speed", std::isfinite(speed) && speed >= .1 && speed <= 4 ? speed : 1.);
}

void Player::setSpeed(double rate) {
    if (!std::isfinite(rate) || rate < 0.1 || rate > 4) return;
    setProperty("speed", rate);
    emit speedEdited(rate);
}

void Player::setVolume(int level) {
    level = qBound(0, level, 100);
    setProperty("volume", level);
    emit volumeEdited(level);
    if (level > 0 && m_muted) {
        setProperty("mute", false);
        emit muteEdited(false);
    }
}

void Player::adjustVolume(int delta) {
    // Consecutive key presses may precede the previous property notification.
    setVolume(getProperty("volume").toInt() + delta);
}

void Player::toggleMute() {
    const bool mute = !getProperty("mute").toBool();
    setProperty("mute", mute);
    emit muteEdited(mute);
}

QString Player::defaultClips() {
#if defined(Q_OS_MACOS) && defined(FRAMEDECK_SMOKE)
    const auto folder = qEnvironmentVariable("FRAMEDECK_SMOKE_DIR");
    if (!folder.isEmpty()) return QDir(folder).filePath("Clips");
#endif
#ifdef Q_OS_MACOS
    return QDir(QStandardPaths::writableLocation(QStandardPaths::MoviesLocation)).filePath("FrameDeck");
#else
    return QDir(QCoreApplication::applicationDirPath()).filePath("Clips");
#endif
}

bool Player::prepareClips() {
    const QFileInfo info(defaultClips());
    if (!info.isAbsolute() || (!info.exists() && !QDir().mkpath(info.filePath()))) return false;
    const QFileInfo created(info.filePath());
    return created.isDir() && !created.isSymLink() && !created.isJunction();
}

QVariantMap Player::exportTracks() {
    QVariantList audio;
    int subtitles = 0, videos = 0, selected = -1, videoStream = -1;
    for (const auto &item : getProperty("track-list").toList()) {
        const auto track = item.toMap();
        if (track.value("external").toBool()) continue;
        const auto type = track.value("type").toString();
        if (type == "video" && !track.value("albumart").toBool()) {
            ++videos;
            if (track.value("selected").toBool()) videoStream = track.value("ff-index", -1).toInt();
        }
        if (type == "sub") ++subtitles;
        if (type != "audio") continue;
        if (track.value("selected").toBool()) selected = audio.size();
        QStringList label {QString("音轨 %1").arg(audio.size() + 1)};
        for (const auto &key : {"title","lang","codec"}) {
            const auto value = track.value(key).toString();
            if (!value.isEmpty()) label << value;
        }
        audio << QVariantMap{{"label", label.join(" · ")}, {"stream", track.value("ff-index", -2)}};
    }
    return {{"audio",audio},{"selected",selected},{"subtitles",subtitles},{"videos",videos},{"videoStream",videoStream}};
}

QString Player::checkPrecision() {
    const auto gamma = getProperty("video-params/gamma").toString();
    if (gamma == "st428") return "暂不支持影院 HDR 转换";
    return {};
}

void Player::mark(bool end, bool toEnd) {
    const auto shot = snapshot();
    if (shot.isEmpty()) {
        emit problem("请等待画面定位完成后再标记");
        return;
    }
    stopLoop();
    // mpv's playback PTS is in seconds. Never derive a boundary from nominal fps.
    const auto t = toEnd ? m_duration : shot.value("time").toDouble();
    if (end) m_b = t;
    else m_a = t;
    emit selectionChanged();
}

void Player::moveMark(bool end, double seconds) {
    if (!m_loaded || busy() || !isCurrent(this) || !std::isfinite(seconds) ||
        seconds < 0 || seconds > m_duration || (end ? m_b : m_a) < 0 ||
        (end ? seconds <= m_a : m_b >= 0 && seconds >= m_b)) return;
    stopLoop();
    setProperty("pause", true);
    if (end && seconds == m_duration) {
        m_b = m_duration;
        emit selectionChanged();
        return;
    }
    jump(seconds);
    m_moving = end ? Moving::B : Moving::A;
}

void Player::stopLoop() {
    if (!m_looping) return;
    m_looping = false;
    setProperty("ab-loop-b", "no");
    setProperty("ab-loop-a", "no");
    emit selectionChanged();
}

void Player::resetSelection() {
    m_moving = Moving::None;
    stopLoop();
    m_a = m_b = -1;
    emit selectionChanged();
}

void Player::toggleLoop() {
    if (m_looping) {
        stopLoop();
        return;
    }
    if (busy() || m_a < 0 || m_b <= m_a) return;
    setProperty("ab-loop-a", m_a);
    setProperty("ab-loop-b", m_b);
    m_looping = true;
    emit selectionChanged();
    jump(m_a);
    m_holdEnd = false;
    setProperty("pause", false);
}

void Player::toggle() {
    if (m_path.isEmpty() || m_loading) return;
    if (getProperty("eof-reached").toBool()) {
        jump(0);
        m_holdEnd = false;
        setProperty("pause", false);
    } else {
        m_holdEnd = !getProperty("pause").toBool();
        // The last pause notification may still refer to the outgoing file.
        command({"cycle", "pause"});
    }
}

QVariantMap Player::snapshot() {
    if (!m_loaded || busy() || m_duration <= 0 || !isCurrent(this)
        || getProperty("seeking").toBool())
        return {};
    bool ok = false;
    const auto pos = getProperty("time-pos").toDouble(&ok);
    if (!ok || pos < 0 || !std::isfinite(pos)) return {};
    return {{"path", m_path}, {"time", pos}};
}

void Player::shutdown() {
    // Stop before Qt releases the render context, including closes during loading.
    disconnect(mpvController(), nullptr, this, nullptr);
    if (!m_path.isEmpty()) commandBlocking({"stop"});
}
