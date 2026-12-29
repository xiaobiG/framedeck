#include "updates.h"
#include <QCoreApplication>
#include <QDateTime>
#include <QDesktopServices>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QRegularExpression>
#include <QTimer>
#include <QVersionNumber>

#ifdef FRAMEDECK_SPARKLE
#import <Sparkle/Sparkle.h>

// Refuse to start an installation or restart while media is being written.
@interface FrameDeckUpdateDelegate : NSObject <SPUUpdaterDelegate> {
@public
    QPointer<QObject> _window;
}
@end

@implementation FrameDeckUpdateDelegate
- (BOOL)updaterShouldRelaunchApplication:(SPUUpdater *)updater {
    return _window && !_window->property("hasWork").toBool();
}

- (BOOL)updater:(SPUUpdater *)updater mayPerformUpdateCheck:(SPUUpdateCheck)check error:(NSError **)error {
    if ([self updaterShouldRelaunchApplication:updater]) return YES;
    if (error) *error = [NSError errorWithDomain:@"io.github.xiaobig.FrameDeck" code:1
        userInfo:@{NSLocalizedDescriptionKey: @"请等文件任务结束后再更新。"}];
    return NO;
}

- (BOOL)updater:(SPUUpdater *)updater shouldProceedWithUpdate:(SUAppcastItem *)item
    updateCheck:(SPUUpdateCheck)check error:(NSError **)error {
    return [self updater:updater mayPerformUpdateCheck:check error:error];
}
@end
#endif

struct UpdateEngine {
#ifdef FRAMEDECK_SPARKLE
    FrameDeckUpdateDelegate *delegate = nil;
    SPUStandardUpdaterController *controller = nil;
#endif
};

namespace {
const QString releases = QStringLiteral("https://github.com/xiaobiG/framedeck/releases");
constexpr int maxResponse = 512 * 1024;
}

MacUpdates::MacUpdates(const QString &settingsFile) : m_engine(std::make_unique<UpdateEngine>()) {
    if (!settingsFile.isEmpty())
        m_settings = new QSettings(settingsFile, QSettings::IniFormat, this);
}

MacUpdates::~MacUpdates() = default;

void MacUpdates::attach(QObject *window) {
    m_window = window;
    if (!m_settings) {
        m_status = "临时模式仅支持手动检查。";
        emit changed();
        return;
    }
#ifdef FRAMEDECK_SPARKLE
    // Sparkle uses the app's standard preferences. Isolated libraries must not change them.
    if (!qEnvironmentVariableIsSet("FRAMEDECK_DATA_DIR")) {
        m_engine->delegate = [FrameDeckUpdateDelegate new];
        m_engine->delegate->_window = window;
        m_engine->controller = [[SPUStandardUpdaterController alloc] initWithStartingUpdater:NO
            updaterDelegate:m_engine->delegate userDriverDelegate:nil];
        NSError *error = nil;
        if (![m_engine->controller.updater startUpdater:&error]) {
            m_engine->controller = nil;
            m_status = "签名更新未能启动，当前仅检查发布页。";
        } else {
            emit changed();
            return;
        }
    }
#endif
    auto *timer = new QTimer(this);
    connect(timer, &QTimer::timeout, this, &MacUpdates::scheduled);
    timer->start(15 * 60 * 1000);
    QTimer::singleShot(15000, this, &MacUpdates::scheduled);
    emit changed();
}

QString MacUpdates::version() const {
    return QCoreApplication::applicationVersion();
}

bool MacUpdates::signedUpdates() const {
#ifdef FRAMEDECK_SPARKLE
    return m_engine->controller != nil;
#else
    return false;
#endif
}

bool MacUpdates::automatic() const {
#ifdef FRAMEDECK_SPARKLE
    if (signedUpdates()) return m_engine->controller.updater.automaticallyChecksForUpdates;
#endif
    // Malformed INI strings must never silently opt the user in.
    return m_settings && m_settings->value("checkUpdates").toString() == "true";
}

void MacUpdates::setAutomatic(bool on) {
    if (!m_settings || on == automatic()) return;
#ifdef FRAMEDECK_SPARKLE
    if (signedUpdates()) {
        if (!on) m_engine->controller.updater.automaticallyDownloadsUpdates = NO;
        m_engine->controller.updater.automaticallyChecksForUpdates = on;
        emit changed();
        return;
    }
#endif
    m_settings->setValue("checkUpdates", on);
    m_settings->sync();
    if (!on && m_background && m_reply) m_reply->abort();
    emit changed();
    if (on) QTimer::singleShot(500, this, &MacUpdates::scheduled);
}

bool MacUpdates::downloads() const {
#ifdef FRAMEDECK_SPARKLE
    return signedUpdates() && automatic() && m_engine->controller.updater.automaticallyDownloadsUpdates;
#else
    return false;
#endif
}

void MacUpdates::setDownloads(bool on) {
#ifdef FRAMEDECK_SPARKLE
    if (!signedUpdates() || !automatic()) return;
    m_engine->controller.updater.automaticallyDownloadsUpdates = on;
    emit changed();
#else
    Q_UNUSED(on);
#endif
}

void MacUpdates::check() {
#ifdef FRAMEDECK_SPARKLE
    if (signedUpdates()) {
        if (m_engine->controller.updater.canCheckForUpdates) [m_engine->controller checkForUpdates:nil];
        return;
    }
#endif
    request(false);
}

bool MacUpdates::checkDue(qint64 last, qint64 now) {
    return last <= 0 || last > now || now - last >= 86400;
}

void MacUpdates::scheduled() {
    if (!automatic() || checking() || !m_window || m_window->property("hasWork").toBool()) return;
    if (checkDue(m_settings->value("lastUpdateCheck", 0).toLongLong(), QDateTime::currentSecsSinceEpoch()))
        request(true);
}

void MacUpdates::request(bool background) {
    if (checking()) return;
    if (!m_network) m_network = new QNetworkAccessManager(this);
    QNetworkRequest req(QUrl("https://api.github.com/repos/xiaobiG/framedeck/releases/latest"));
    req.setRawHeader("Accept", "application/vnd.github+json");
    req.setRawHeader("User-Agent", "FrameDeck-macOS");
    req.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    req.setAttribute(QNetworkRequest::CookieLoadControlAttribute, QNetworkRequest::Manual);
    req.setAttribute(QNetworkRequest::CookieSaveControlAttribute, QNetworkRequest::Manual);
    auto *reply = m_network->get(req);
    m_reply = reply;
    m_background = background;
    reply->setReadBufferSize(maxResponse + 1);
    connect(reply, &QIODevice::readyRead, reply, [reply] {
        if (reply->bytesAvailable() > maxResponse) reply->abort();
    });
    QTimer::singleShot(15000, reply, [reply] { if (!reply->isFinished()) reply->abort(); });
    connect(reply, &QNetworkReply::finished, this, [this, reply, background] { finish(reply, background); });
    m_status = "正在检查 GitHub 上的 Mac 正式版…";
    emit changed();
}

QString MacUpdates::releaseVersion(const QByteArray &json) {
    const auto obj = QJsonDocument::fromJson(json).object();
    if (obj.value("draft") != QJsonValue(false) || obj.value("prerelease") != QJsonValue(false))
        return {};
    const QString tag = obj.value("tag_name").toString();
    static const QRegularExpression format(
        R"(^macos-v((?:0|[1-9][0-9]{0,5})\.(?:0|[1-9][0-9]{0,5})\.(?:0|[1-9][0-9]{0,5}))\z)");
    const auto match = format.match(tag);
    if (!match.hasMatch()) return {};
    const auto number = match.captured(1);
    const auto file = "FrameDeck-" + number + "-macOS-arm64.dmg";
    const auto prefix = releases + "/download/" + tag + "/";
    for (const auto &entry : obj.value("assets").toArray()) {
        const auto asset = entry.toObject();
        if (asset.value("name").toString() == file && asset.value("state").toString() == "uploaded" &&
            asset.value("size").toInteger() > 0 && asset.value("browser_download_url").toString() == prefix + file)
            return number;
    }
    return {};
}

void MacUpdates::finish(QNetworkReply *reply, bool background) {
    const int code = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    const bool success = code == 200 && reply->error() == QNetworkReply::NoError;
    const auto latest = success ? releaseVersion(reply->readAll()) : QString();
    m_reply.clear();
    reply->deleteLater();
    if (background && !automatic()) {
        m_status.clear();
        emit changed();
        return;
    }
    if (m_settings && (background || automatic())) {
        m_settings->setValue("lastUpdateCheck", QDateTime::currentSecsSinceEpoch());
        m_settings->sync();
    }
    m_available.clear();
    if (code == 404) m_status = "GitHub 暂无 Mac 正式版。";
    else if (code == 429 || (code == 403 && reply->rawHeader("X-RateLimit-Remaining") == "0"))
        m_status = "GitHub 请求已达上限，请稍后重试或直接查看发布页。";
    else if (!success) m_status = "无法连接 GitHub，请稍后重试。";
    else if (latest.isEmpty()) m_status = "最新发布中没有可用的 Apple Silicon 安装包。";
    else if (QVersionNumber::fromString(latest) <= QVersionNumber::fromString(version()))
        m_status = "当前版本已是最新。";
    else {
        m_available = latest;
        m_status = "发现新版本 " + latest + "，可前往发布页下载。";
        if (background) emit found(latest);
    }
    emit changed();
}

void MacUpdates::openReleases() {
    // Never follow arbitrary URLs or run files supplied by the JSON response.
    const QString link = m_available.isEmpty() ? releases : releases + "/tag/macos-v" + m_available;
    QDesktopServices::openUrl(QUrl(link));
}
