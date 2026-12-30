#include "waveform.h"
#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QProcess>
#include <QtEndian>
#include <algorithm>
#include <cmath>
#ifdef Q_OS_WIN
#include "preview_process.h"
#else
#include <sys/resource.h>
#endif

namespace {
constexpr int rate = 12000;
constexpr int maxBins = 360000;
}

Waveform::Waveform() {
    m_pool.setMaxThreadCount(1);
    m_pool.setThreadPriority(QThread::LowPriority);
}

Waveform::~Waveform() {
    ++m_id;
    m_pool.clear();
    m_pool.waitForDone();
}

void Waveform::load(const QString &file, int stream, double duration) {
    if (m_path == file && stream == m_stream && duration == m_duration) return;
    const auto id = ++m_id;
    m_pool.clear();
    m_peaks.clear();
    m_path = file;
    m_stream = stream;
    m_duration = duration;
    m_loading = stream >= 0 && QDir::isAbsolutePath(file) && duration > 0 && duration < 1e9;
    emit changed();
    if (!m_loading) return;
    // Keep up to 500 peaks/second, with a hard memory limit for long media.
    m_stride = qMax(rate / 500, int(std::ceil(duration * rate / maxBins)));
    m_pool.start([this, id, file, stream, duration, stride = m_stride] {
        decode(id, file, stream, duration, stride);
    });
}

void Waveform::decode(quint64 id, const QString &file, int stream, double duration, int stride) {
    if (id != m_id) return;
    QProcess reader;
    reader.setStandardErrorFile(QProcess::nullDevice());
    const QDir bin(QCoreApplication::applicationDirPath());
#ifdef Q_OS_WIN
    configurePreviewProcess(reader);
    reader.setProgram(bin.filePath("Tools/ffmpeg.exe"));
    QStringList args;
#else
    reader.setChildProcessModifier([] { setpriority(PRIO_PROCESS, 0, 12); });
    // The supervisor closes the decoder if this instance is cancelled or
    // disappears. Respect stream delay and gaps before measuring the peaks.
    reader.setProgram(bin.filePath("FrameDeckWatch"));
    QStringList args{"ffmpeg"};
#endif
    args.append(QStringList{
        "-v", "error", "-nostdin", "-threads", "1", "-filter_threads", "1",
        "-protocol_whitelist", "file,pipe", "-i", file, "-map", "0:" + QString::number(stream),
        "-t", QString::number(duration, 'f', 6), "-vn", "-sn", "-dn",
        "-af", "aresample=12000:async=1:first_pts=0", "-ac", "2", "-f", "s16le", "pipe:1"
    });
    reader.setArguments(args);
    reader.start();
    QList<quint16> peaks;
    QByteArray pcm;
    int samples = 0;
    int maximum = 0;
    int delivered = 0;
    QElapsedTimer publish, progress;
    publish.start();
    progress.start();
    auto update = [&](bool done) {
        // Transfer only the newly completed bins. A late callback from a
        // previous source must never repaint a new clip with the old audio.
        auto more = peaks.mid(delivered);
        delivered = peaks.size();
        QMetaObject::invokeMethod(this, [this, id, done, more = std::move(more)] {
            if (id != m_id) return;
            m_peaks.append(more);
            m_loading = !done;
            emit changed();
        }, Qt::QueuedConnection);
        publish.restart();
    };
    bool ok = reader.waitForStarted(3000);
    while (ok && id == m_id) {
        const bool done = reader.state() == QProcess::NotRunning;
        if (!done) reader.waitForReadyRead(75);
        pcm += reader.readAllStandardOutput();
        const auto size = pcm.size() - pcm.size() % 4;
        if (size) progress.restart();
        for (qsizetype i = 0; i < size && peaks.size() < maxBins; i += 4) {
            const auto *pair = pcm.constData() + i;
            maximum = std::max({maximum, std::abs(int(qFromLittleEndian<qint16>(pair))),
                                std::abs(int(qFromLittleEndian<qint16>(pair + 2)))});
            if (++samples == stride) {
                peaks.append(quint16(maximum));
                maximum = samples = 0;
            }
        }
        pcm.remove(0, size);
        if (done) {
            ok = reader.exitStatus() == QProcess::NormalExit && reader.exitCode() == 0;
            break;
        }
        if (progress.elapsed() > 20000) { ok = false; break; }
        if (publish.elapsed() >= 180 && peaks.size() > delivered) update(false);
    }
    if (reader.state() != QProcess::NotRunning) {
#ifdef Q_OS_WIN
        reader.kill();
        reader.waitForFinished(1000);
#else
        reader.closeWriteChannel();
        if (!reader.waitForFinished(2200)) {
            reader.kill();
            reader.waitForFinished(1000);
        }
#endif
    }
    if (id != m_id) return;
    if (!ok) {
        QMetaObject::invokeMethod(this, [this, id] {
            if (id != m_id) return;
            m_peaks.clear();
            m_loading = false;
            emit changed();
        }, Qt::QueuedConnection);
        return;
    }
    if (samples && peaks.size() < maxBins) peaks.append(quint16(maximum));
    update(true);
}

double Waveform::coverage() const {
    if (!m_loading) return available() ? 1. : 0.;
    return qMin(1., m_peaks.size() * double(m_stride) / rate / m_duration);
}

QVariantList Waveform::bars(double start, double end, int columns) const {
    QVariantList result;
    if (!available() || columns < 1 || columns > 4096 || !(start >= 0 && end > start && end <= m_duration + .01))
        return result;
    const double scale = double(rate) / m_stride;
    const double step = (end - start) * scale / columns;
    result.reserve(columns);
    const int size = int(m_peaks.size());
    for (int i = 0; i < columns; ++i) {
        const int first = std::clamp(int(std::floor(start * scale + step*i)), 0, size);
        const int last = std::clamp(int(std::ceil(start * scale + step*(i+1))), first, size);
        int peak = 0;
        for (int j = first; j < last; ++j) peak = qMax(peak, int(m_peaks[j]));
        result.append(peak);
    }
    return result;
}
