#include "preview_process.h"
#include <QCache>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QElapsedTimer>
#include <QMutex>
#include <QQmlEngine>
#include <QQuickImageProvider>
#include <QThreadPool>
#include <atomic>

namespace {
struct Cache {
    QMutex mutex;
    QCache<QString, QImage> images{16 * 1024 * 1024};
    QString failedSheet;
};

class Request final : public QQuickImageResponse, public QRunnable {
public:
    Request(const QString &id, Cache &cache) : m_id(id), m_cache(cache) {
        setAutoDelete(false); // QML releases the response after finished().
    }
    void cancel() override { m_cancelled = true; }
    QQuickTextureFactory *textureFactory() const override {
        return QQuickTextureFactory::textureFactoryForImage(m_image);
    }
    void run() override {
        if (!m_cancelled) m_image = load();
        if (m_image.isNull()) {
            m_image = QImage(1, 1, QImage::Format_ARGB32_Premultiplied);
            m_image.fill(Qt::transparent);
        }
        emit finished();
    }

private:
    QImage load() {
        // kind / time or sheet coordinates / revision / UTF-8 path in hex.
        const auto parts = m_id.split('/');
        if (parts.size() != 4) return {};
        const bool sheet = parts[0] == "sheet";
        const auto fields = parts[1].split('-');
        if (fields.size() != (sheet ? 4 : 1)) return {};
        bool valid = false;
        const auto ms = fields[0].toLongLong(&valid);
        const int span = fields.value(1).toInt();
        const int count = sheet ? fields[2].toInt() : 1;
        const int index = fields.value(3).toInt();
        if (sheet && (count < 2 || count > 18 || span < count*80 || span > 18000 ||
                      index < 0 || index >= count)) return {};
        const QString path = QString::fromUtf8(QByteArray::fromHex(parts[3].toLatin1()));
        const QFileInfo file(path);
        if (!valid || ms < 0 || path.contains(QChar::Null) || !file.isAbsolute() || !file.isFile()) return {};
        const auto key = parts[0] + '/' + parts[1].section('-', 0, 2) + '/' + path + '/' +
            QString::number(file.size()) + '/' + QString::number(file.lastModified().toMSecsSinceEpoch());
        const auto revisionKey = key + '/' + parts[2];
        auto cell = [count, index](const QImage &image) {
            if (count == 1) return image;
            const int width = image.width() / count;
            return image.copy(index * width, 0, width, image.height());
        };
        {
            QMutexLocker lock(&m_cache.mutex);
            if (const auto *hit = m_cache.images.object(key)) return cell(*hit);
            if (sheet && m_cache.failedSheet == revisionKey) return {};
        }
        if (m_cancelled) return {};
        // A damaged stream should not trigger a fresh timeout for every cell.
        auto failed = [&]() {
            if (sheet && !m_cancelled) {
                QMutexLocker lock(&m_cache.mutex);
                m_cache.failedSheet = revisionKey;
            }
            return QImage{};
        };
        const QString box = parts[0] == "hover" ? "384:216" : "208:118";
        QProcess decoder;
        configurePreviewProcess(decoder);
        decoder.setStandardErrorFile(QProcess::nullDevice());
        QStringList args{
            "-nostdin", "-v", "error", "-threads", "1", "-filter_threads", "1",
            "-protocol_whitelist", "file,pipe", "-ss", QString::number(ms / 1000., 'f', 3)
        };
        QString filter = "scale=" + box + ":force_original_aspect_ratio=decrease:flags=bilinear";
        if (sheet) {
            args << "-t" << QString::number(span / 1000., 'f', 3);
            filter = QString("fps=%1/%2:start_time=0:round=near,").arg(count*1000).arg(span) +
                filter + QString(",tile=%1x1").arg(count);
        }
        args.append(QStringList{
            "-i", path, "-map", "0:V:0", "-frames:v", "1", "-an", "-sn", "-dn",
            "-vf", filter, "-c:v", "bmp", "-pix_fmt", "bgr24", "-f", "image2pipe", "pipe:1"
        });
        decoder.start(QDir(QCoreApplication::applicationDirPath()).filePath("Tools/ffmpeg.exe"), args);
        QElapsedTimer clock;
        clock.start();
        while (decoder.state() != QProcess::NotRunning) {
            if (m_cancelled || clock.elapsed() > (sheet ? 8000 : 4000) || decoder.bytesAvailable() > 2 * 1024 * 1024) {
                decoder.kill();
                decoder.waitForFinished(2500);
                return failed();
            }
            decoder.waitForFinished(35);
        }
        if (m_cancelled || decoder.exitCode() || decoder.exitStatus() != QProcess::NormalExit) return failed();
        const auto image = QImage::fromData(decoder.readAllStandardOutput(), "BMP");
        if (image.isNull() || image.width() % count || m_cancelled) return failed();
        {
            QMutexLocker lock(&m_cache.mutex);
            m_cache.images.insert(key, new QImage(image), int(image.sizeInBytes()));
        }
        return cell(image);
    }
    const QString m_id;
    Cache &m_cache;
    std::atomic_bool m_cancelled{false};
    QImage m_image;
};

class Previews final : public QQuickAsyncImageProvider {
public:
    Previews() {
        for (auto *pool : {&m_background, &m_interactive}) {
            pool->setMaxThreadCount(1);
            pool->setThreadPriority(QThread::LowPriority);
        }
    }
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &) override {
        auto *request = new Request(id, m_cache);
        // Serial sheet requests share one cached decode. Hover remains responsive
        // even when a large filmstrip is being computed.
        if (id.startsWith("hover/")) m_interactive.start(request, 1);
        else if (id.startsWith("cover/")) m_interactive.start(request);
        else m_background.start(request);
        return request;
    }
private:
    Cache m_cache;
    QThreadPool m_background;
    QThreadPool m_interactive;
};
}

void installPreviews(QQmlEngine &engine) {
    engine.addImageProvider("preview", new Previews);
}
