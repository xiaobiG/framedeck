// AVFoundation is only used for optional local thumbnails. Timing, marks,
// playback and export stay with libmpv and the Rust media core.
#import <AVFoundation/AVFoundation.h>
#include <QCache>
#include <QFile>
#include <QMutex>
#include <QQmlEngine>
#include <QQuickImageProvider>
#include <QThreadPool>
#include <QUrl>
#include <atomic>
#include <memory>
#include <sys/stat.h>

namespace {
QImage thumbnail(CGImageRef source) {
    const auto w = CGImageGetWidth(source);
    const auto h = CGImageGetHeight(source);
    if (!w || !h || w > 512 || h > 512) return {};
    QImage image(int(w), int(h), QImage::Format_ARGB32_Premultiplied);
    auto space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    auto ctx = CGBitmapContextCreate(image.bits(), w, h, 8, image.bytesPerLine(), space,
        uint32_t(kCGImageAlphaPremultipliedFirst) | uint32_t(kCGBitmapByteOrder32Host));
    CGColorSpaceRelease(space);
    if (!ctx) return {};
    CGContextDrawImage(ctx, CGRectMake(0, 0, w, h), source);
    CGContextRelease(ctx);
    return image;
}

struct Cache {
    QMutex mutex;
    QCache<QString, QImage> images{16 * 1024 * 1024};
};

class Request final : public QQuickImageResponse, public QRunnable {
public:
    Request(QString id, Cache &cache) : m_id(std::move(id)), m_cache(cache) {
        setAutoDelete(false); // QML releases the response after finished().
    }

    void cancel() override { m_cancelled = true; }
    QQuickTextureFactory *textureFactory() const override {
        return QQuickTextureFactory::textureFactoryForImage(m_image);
    }
    void run() override {
        @autoreleasepool {
            if (!m_cancelled) m_image = load();
            // Unsupported containers keep the neutral placeholder and live seek.
            if (m_image.isNull()) {
                m_image = QImage(1, 1, QImage::Format_ARGB32_Premultiplied);
                m_image.fill(Qt::transparent);
            }
        }
        emit finished();
    }

private:
    QImage load() {
        // kind / milliseconds / media revision / UTF-8 local path (hex)
        const auto parts = m_id.split('/');
        if (parts.size() != 4) return {};
        const bool hover = parts[0] == "hover";
        const bool cover = parts[0] == "cover";
        const auto path = QByteArray::fromHex(parts[3].toLatin1());
        struct stat file{};
        if (!path.startsWith('/') || path.contains('\0') || stat(path, &file) || !S_ISREG(file.st_mode))
            return {};
        const auto key = parts[0] + '/' + parts[1] + '/' + parts[3] + '/' +
            QString::number(file.st_dev) + '/' + QString::number(file.st_ino) + '/' +
            QString::number(file.st_ctimespec.tv_sec) + '/' + QString::number(file.st_ctimespec.tv_nsec);
        {
            QMutexLocker lock(&m_cache.mutex);
            if (const auto *hit = m_cache.images.object(key)) return *hit;
        }
        if (m_cancelled) return {};
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path.constData()
            isDirectory:NO relativeToURL:nil];
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:url options:nil];
        AVAssetImageGenerator *generator = [AVAssetImageGenerator assetImageGeneratorWithAsset:asset];
        generator.appliesPreferredTrackTransform = YES;
        generator.maximumSize = hover ? CGSizeMake(384, 216) : CGSizeMake(208, 118);
        const auto tolerance = CMTimeMake(hover || parts[0] == "frame" ? 0 : (cover ? 1000 : 100), 1000);
        generator.requestedTimeToleranceBefore = tolerance;
        generator.requestedTimeToleranceAfter = tolerance;
        const auto time = CMTimeMake(parts[1].toLongLong(), 1000);
        const auto image = std::make_shared<QImage>();
        dispatch_semaphore_t ready = dispatch_semaphore_create(0);
        // No captured Qt object survives cancellation. Late callbacks can
        // only update their own image, never the next clip or hover target.
        [generator generateCGImagesAsynchronouslyForTimes:@[[NSValue valueWithCMTime:time]]
            completionHandler:^(CMTime, CGImageRef frame, CMTime, AVAssetImageGeneratorResult result, NSError *) {
                if (result == AVAssetImageGeneratorSucceeded && frame) *image = thumbnail(frame);
                dispatch_semaphore_signal(ready);
            }];
        for (int n = 0; n < 100 && !m_cancelled; ++n) {
            if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 25 * NSEC_PER_MSEC)) == 0) {
                if (!image->isNull() && !m_cancelled) {
                    QMutexLocker lock(&m_cache.mutex);
                    m_cache.images.insert(key, new QImage(*image), int(image->sizeInBytes()));
                }
                return *image;
            }
        }
        [generator cancelAllCGImageGeneration];
        return {};
    }
    const QString m_id;
    Cache &m_cache;
    std::atomic_bool m_cancelled{false};
    QImage m_image;
};

class Previews final : public QQuickAsyncImageProvider {
public:
    Previews() {
        m_pool.setMaxThreadCount(2);
        m_pool.setThreadPriority(QThread::LowPriority);
    }
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &) override {
        auto *request = new Request(id, m_cache);
        m_pool.start(request, id.startsWith("hover/") ? 2 : id.startsWith("cover/") ? 0 : 1);
        return request;
    }
private:
    Cache m_cache;
    QThreadPool m_pool;
};
}

void installPreviews(QQmlEngine &engine) {
    engine.addImageProvider("preview", new Previews);
}
