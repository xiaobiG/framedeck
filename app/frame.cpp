#include "player.h"
#include <framedeck_bridge/src/lib.cxxqt.h>
#include <QBuffer>
#include <QClipboard>
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QMimeData>
#include <QTemporaryFile>
#include <QScopeGuard>
#include <utility>

namespace {
QImage capture(mpv_handle *mpv) {
    const char *args[] = {"screenshot-raw", "video", "bgr0", nullptr};
    mpv_node reply{};
    if (mpv_command_ret(mpv, args, &reply) < 0) return {};
    const auto release = qScopeGuard([&] { mpv_free_node_contents(&reply); });
    if (reply.format != MPV_FORMAT_NODE_MAP) return {};
    const auto fields = reply.u.list;
    int w = 0, h = 0, stride = 0;
    const mpv_byte_array *bytes = nullptr;
    for (int i = 0; i < fields->num; ++i) {
        const QByteArrayView key(fields->keys[i]);
        const auto &v = fields->values[i];
        if (v.format == MPV_FORMAT_BYTE_ARRAY && key == "data") bytes = v.u.ba;
        if (v.format != MPV_FORMAT_INT64) continue;
        if (key == "w") w = int(v.u.int64);
        if (key == "h") h = int(v.u.int64);
        if (key == "stride") stride = int(v.u.int64);
    }
    if (!bytes || !bytes->data || w <= 0 || h <= 0 || stride < qint64(w) * 4 ||
        size_t(h - 1) * stride + size_t(w) * 4 > bytes->size) return {};
    return QImage(static_cast<const uchar *>(bytes->data), w, h, stride, QImage::Format_RGB32).copy();
}

QString writeFrame(const QDir &folder, const QString &stem, const QByteArray &data, bool png) {
    QTemporaryFile file(folder.filePath(".frame-XXXXXX.part"));
    if (data.isEmpty() || !file.open() || file.write(data) != data.size() || !file.flush()) return {};
    file.close();
    for (int i = 0; i < 1000; ++i) {
        const auto name = stem + (i ? QString(" (%1)").arg(i) : QString()) + (png ? ".png" : ".jpg");
        const auto path = folder.filePath(name);
        if (file.rename(path)) {
            file.setAutoRemove(false);
            return name;
        }
        if (!QFileInfo::exists(path)) break;
    }
    return {};
}
}

void Player::captureFrame() {
    if (frameBusy()) {
        emit problem("上一张截图还在保存，请稍后再试");
        return;
    }
    const auto shot = snapshot();
    if (shot.isEmpty()) {
        emit problem("请等待画面定位完成后再截图");
        return;
    }
    const auto gamma = getProperty("video-params/gamma").toString();
    bool ok = false;
    const double pts = getProperty("video-pts").toDouble(&ok);
    const auto time = ok && pts >= 0 ? pts : shot.value("time").toDouble();
    const auto ms = qRound64(time * 1000);
    m_frameName = QFileInfo(m_path).completeBaseName().left(130) +
        QString("_%1-%2-%3.%4").arg(ms / 3600000, 2, 10, QChar('0'))
            .arg(ms / 60000 % 60, 2, 10, QChar('0')).arg(ms / 1000 % 60, 2, 10, QChar('0'))
            .arg(ms % 1000, 3, 10, QChar('0'));
    if (gamma == "pq" || gamma == "hlg" || gamma == "st428") {
        m_saving = true;
        emit frameBusyChanged();
        m_writers.start([this, path = m_path, time] {
            QImage image;
            QString error;
            try {
                image = QImage::fromData(hdr_frame(path, time), "PNG");
            } catch (const std::exception &e) {
                error = QString::fromUtf8(e.what());
            }
            QMetaObject::invokeMethod(this, [this, image, error] {
                m_saving = false;
                m_frame = image;
                if (m_frame.isNull()) {
                    emit frameBusyChanged();
                    emit problem(error.isEmpty() ? "无法转换 HDR 截图" : error);
                }
                else emit frameReady();
            });
        });
        return;
    }
    m_frame = capture(mpvController()->mpv());
    if (m_frame.isNull()) emit problem("未能获取视频画面，请暂停后重试");
    else {
        emit frameBusyChanged();
        emit frameReady();
    }
}

void Player::saveFrame(const QString &directory, bool png) {
    const QImage image = std::exchange(m_frame, QImage{});
    if (image.isNull()) return;
    m_saving = true;
    m_writers.start([this, image, stem = m_frameName, directory, png] {
        QBuffer buffer;
        buffer.open(QIODevice::WriteOnly);
        const auto bytes = image.save(&buffer, "PNG") ? buffer.data() : QByteArray();
        QBuffer jpeg;
        jpeg.open(QIODevice::WriteOnly);
        if (!png && !directory.isEmpty()) image.save(&jpeg, "JPG", 95);
        const QString saved = directory.isEmpty() ? QString() :
            writeFrame(QDir(directory), stem, png ? bytes : jpeg.data(), png);
        QMetaObject::invokeMethod(this, [this, image, bytes, saved, directory] {
            m_saving = false;
            emit frameBusyChanged();
            QString status;
            if (!bytes.isEmpty()) {
                auto *mime = new QMimeData;
                mime->setImageData(image);
                mime->setData("image/png", bytes);
#ifdef FRAMEDECK_SMOKE
                if (!qEnvironmentVariableIsEmpty("FRAMEDECK_SMOKE_DIR")) {
                    QObject::setProperty("clipboardPng", mime->data("image/png"));
                    delete mime;
                } else
#endif
                QGuiApplication::clipboard()->setMimeData(mime);
                status = "已复制截图";
            } else status = "截图复制失败";
            if (!directory.isEmpty()) status += saved.isEmpty() ? "，保存失败，请检查目录或磁盘空间" : "  ·  " + saved;
            emit frameSaved(status);
        });
    });
}
