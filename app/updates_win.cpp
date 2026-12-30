#include "updates_win.h"
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDesktopServices>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QRegularExpression>
#include <QTimer>
#include <QVersionNumber>

namespace {
const QString releases = "https://github.com/xiaobiG/framedeck/releases";
constexpr qint64 maxResponse = 4 * 1024 * 1024;
}

WindowsUpdates::WindowsUpdates(const QString &file) {
    if (!file.isEmpty()) m_settings = new QSettings(file, QSettings::IniFormat, this);
    else m_status = "临时模式仅支持手动检查。";
}

void WindowsUpdates::attach(QObject *window) {
    m_window = window;
    if (!m_settings) return;
    auto *timer = new QTimer(this);
    connect(timer, &QTimer::timeout, this, &WindowsUpdates::scheduled);
    timer->start(15 * 60 * 1000);
    QTimer::singleShot(15000, this, &WindowsUpdates::scheduled);
}

QString WindowsUpdates::version() const { return QCoreApplication::applicationVersion(); }

bool WindowsUpdates::automatic() const {
    return m_settings && m_settings->value("windowsAutoCheck").toString() == "true";
}

void WindowsUpdates::setAutomatic(bool on) {
    if (!m_settings || automatic() == on) return;
    m_settings->setValue("windowsAutoCheck", on);
    m_settings->sync();
    emit changed();
    if (on) QTimer::singleShot(15000, this, &WindowsUpdates::scheduled);
}

bool WindowsUpdates::checkDue(qint64 last, qint64 now) {
    return last <= 0 || last > now || now - last >= 86400;
}

void WindowsUpdates::scheduled() {
    if (!automatic() || checking() || !m_window || m_window->property("hasWork").toBool()) return;
    if (checkDue(m_settings->value("windowsLastCheck").toLongLong(), QDateTime::currentSecsSinceEpoch()))
        request(true);
}

WindowsUpdates::Release WindowsUpdates::latest(const QByteArray &data) {
    // Windows uses prereleases; /latest may point at an unrelated macOS DMG.
    static const QRegularExpression tagPattern(
        R"(^v((?:0|[1-9][0-9]{0,5})\.(?:0|[1-9][0-9]{0,5})\.(?:0|[1-9][0-9]{0,5}))\z)");
    static const QRegularExpression digestPattern(R"(^sha256:([0-9a-fA-F]{64})\z)");
    Release best;
    for (const auto &row : QJsonDocument::fromJson(data).array()) {
        const auto item = row.toObject();
        const auto tag = item.value("tag_name").toString();
        const auto number = tagPattern.match(tag).captured(1);
        if (item.value("draft") != QJsonValue(false) || !item.value("prerelease").isBool() ||
            number.isEmpty() || QVersionNumber::fromString(number) <= QVersionNumber::fromString(best.version))
            continue;
        Release candidate{number, "FrameDeck-" + number + "-win64-portable.zip"};
        bool checksum = false;
        for (const auto &entry : item.value("assets").toArray()) {
            const auto asset = entry.toObject();
            const auto name = asset.value("name").toString();
            if (asset.value("state").toString() != "uploaded" || asset.value("size").toInteger() <= 0 ||
                asset.value("browser_download_url").toString() != releases + "/download/" + tag + "/" + name)
                continue;
            if (name == candidate.file + ".sha256") checksum = true;
            if (name != candidate.file) continue;
            candidate.size = asset.value("size").toInteger();
            candidate.sha256 = digestPattern.match(asset.value("digest").toString()).captured(1).toLatin1().toLower();
        }
        if (checksum && candidate.size && !candidate.sha256.isEmpty()) best = candidate;
    }
    return best;
}

void WindowsUpdates::request(bool background) {
    if (checking()) return;
    if (!m_network) m_network = new QNetworkAccessManager(this);
    QNetworkRequest req(QUrl("https://api.github.com/repos/xiaobiG/framedeck/releases?per_page=100"));
    req.setRawHeader("User-Agent", "FrameDeck-Windows");
    req.setRawHeader("Accept", "application/vnd.github+json");
    req.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    req.setAttribute(QNetworkRequest::CookieLoadControlAttribute, QNetworkRequest::Manual);
    req.setAttribute(QNetworkRequest::CookieSaveControlAttribute, QNetworkRequest::Manual);
    m_busy = true;
    m_status = "正在检查 Windows x64 绿色版…";
    emit changed();
    auto *reply = m_network->get(req);
    reply->setReadBufferSize(maxResponse + 1);
    connect(reply, &QIODevice::readyRead, reply, [reply] {
        if (reply->bytesAvailable() > maxResponse) reply->abort();
    });
    QTimer::singleShot(15000, reply, [reply] { if (!reply->isFinished()) reply->abort(); });
    connect(reply, &QNetworkReply::finished, this, [this, reply, background] {
        reply->deleteLater();
        m_busy = false;
        if (background && !automatic()) {
            m_status.clear();
            emit changed();
            return;
        }
        if (automatic()) {
            m_settings->setValue("windowsLastCheck", QDateTime::currentSecsSinceEpoch());
            m_settings->sync();
        }
        const int code = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        if (code == 403 || code == 429) m_status = "GitHub 限制了请求，请稍后重试或查看发布页。";
        else if (code != 200 || reply->error() || reply->bytesAvailable() > maxResponse)
            m_status = "未能读取 GitHub 发布信息，请检查网络后重试。";
        else {
            const auto release = latest(reply->readAll());
            if (release.version.isEmpty()) m_status = "没有找到可校验的 Windows 绿色包。";
            else if (QVersionNumber::fromString(release.version) <= QVersionNumber::fromString(version())) {
                m_release = {};
                m_status = "当前版本已是最新。";
            } else {
                m_release = release;
                m_status = "发现 " + release.version + "，请在发布页下载 " + release.file + " 并校验。";
                emit found(release.version);
            }
        }
        emit changed();
    });
}

void WindowsUpdates::openReleases() {
    QDesktopServices::openUrl(QUrl(canVerify() ? releases + "/tag/v" + m_release.version : releases));
}

bool WindowsUpdates::matches(const Release &release, const QString &path) {
    const QFileInfo info(path);
    if (!info.isFile() || info.fileName() != release.file || info.size() != release.size) return false;
    QFile file(path);
    QCryptographicHash hash(QCryptographicHash::Sha256);
    return file.open(QIODevice::ReadOnly) && hash.addData(&file) && file.error() == QFile::NoError &&
           hash.result().toHex() == release.sha256;
}

void WindowsUpdates::verify(const QUrl &url) {
    if (!url.isLocalFile() || checking() || !canVerify()) return;
    m_busy = true;
    m_status = "正在校验 " + m_release.file + "…";
    emit changed();
    m_verifier.start([this, release = m_release, path = url.toLocalFile()] {
        const bool ok = matches(release, path);
        QMetaObject::invokeMethod(this, [this, ok] {
            m_busy = false;
            m_status = ok ? "SHA-256 一致。退出程序，解压到新目录，复制旧 Data，保留旧包和 Clips。"
                          : "校验失败：请核对文件名、大小和来源，勿解压使用。";
            emit changed();
        }, Qt::QueuedConnection);
    });
}
