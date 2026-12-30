#pragma once

#include <QPointer>
#include <QSettings>
#include <QThreadPool>
#include <QUrl>

class QNetworkAccessManager;

class WindowsUpdates final : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString version READ version CONSTANT)
    Q_PROPERTY(QString status READ status NOTIFY changed)
    Q_PROPERTY(bool automatic READ automatic WRITE setAutomatic NOTIFY changed)
    Q_PROPERTY(bool checking READ checking NOTIFY changed)
    Q_PROPERTY(bool signedUpdates READ signedUpdates CONSTANT)
    Q_PROPERTY(bool downloads READ downloads CONSTANT)
    Q_PROPERTY(bool canVerify READ canVerify NOTIFY changed)
public:
    struct Release {
        QString version;
        QString file;
        qint64 size = 0;
        QByteArray sha256;
    };
    explicit WindowsUpdates(const QString &file);
    void attach(QObject *window);
    QString version() const;
    QString status() const { return m_status; }
    bool automatic() const;
    bool signedUpdates() const { return false; }
    bool downloads() const { return false; }
    bool checking() const { return m_busy; }
    bool canVerify() const { return !m_release.sha256.isEmpty(); }
    void setAutomatic(bool on);
    Q_INVOKABLE void check() { request(false); }
    Q_INVOKABLE void openReleases();
    Q_INVOKABLE void verify(const QUrl &url);
    static Release latest(const QByteArray &data);
    static bool matches(const Release &release, const QString &path);
    static bool checkDue(qint64 last, qint64 now);
signals:
    void changed();
    void found(const QString &version);
private:
    void scheduled();
    void request(bool background);
    QPointer<QObject> m_window;
    QSettings *m_settings = nullptr;
    QNetworkAccessManager *m_network = nullptr;
    Release m_release;
    bool m_busy = false;
    QString m_status;
    QThreadPool m_verifier;
};
