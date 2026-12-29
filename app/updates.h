#pragma once

#include <QObject>
#include <QPointer>
#include <QSettings>
#include <memory>

class QNetworkAccessManager;
class QNetworkReply;
struct UpdateEngine;

class MacUpdates final : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString version READ version CONSTANT)
    Q_PROPERTY(QString status READ status NOTIFY changed)
    Q_PROPERTY(bool automatic READ automatic WRITE setAutomatic NOTIFY changed)
    Q_PROPERTY(bool downloads READ downloads WRITE setDownloads NOTIFY changed)
    Q_PROPERTY(bool signedUpdates READ signedUpdates NOTIFY changed)
    Q_PROPERTY(bool checking READ checking NOTIFY changed)
    Q_PROPERTY(QString available READ available NOTIFY changed)
public:
    explicit MacUpdates(const QString &settingsFile);
    ~MacUpdates() override;
    void attach(QObject *window);
    QString version() const;
    QString status() const { return m_status; }
    QString available() const { return m_available; }
    bool automatic() const;
    bool downloads() const;
    bool signedUpdates() const;
    bool checking() const { return !m_reply.isNull(); }
    void setAutomatic(bool on);
    void setDownloads(bool on);
    Q_INVOKABLE void check();
    Q_INVOKABLE void openReleases();
    static QString releaseVersion(const QByteArray &json);
    static bool checkDue(qint64 last, qint64 now);

signals:
    void changed();
    void found(const QString &version);

private:
    void scheduled();
    void request(bool background);
    void finish(QNetworkReply *reply, bool background);
    std::unique_ptr<UpdateEngine> m_engine;
    QPointer<QObject> m_window;
    QSettings *m_settings = nullptr;
    QNetworkAccessManager *m_network = nullptr;
    QPointer<QNetworkReply> m_reply;
    bool m_background = false;
    QString m_status;
    QString m_available;
};
