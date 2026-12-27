#pragma once

#include <MpvAbstractItem>
#include <QImage>
#include <QThreadPool>
#include <QUrl>
#include <QVariantMap>

class Player : public MpvAbstractItem {
    Q_OBJECT
    Q_PROPERTY(QString source READ source NOTIFY changed)
    Q_PROPERTY(QString name READ name NOTIFY changed)
    Q_PROPERTY(QString videoInfo READ videoInfo NOTIFY videoInfoChanged)
    Q_PROPERTY(int audioStream READ audioStream NOTIFY videoInfoChanged)
    Q_PROPERTY(double position READ position NOTIFY changed)
    Q_PROPERTY(double displayPosition READ displayPosition NOTIFY changed)
    Q_PROPERTY(double duration READ duration NOTIFY changed)
    Q_PROPERTY(bool paused READ paused NOTIFY changed)
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    Q_PROPERTY(bool frameBusy READ frameBusy NOTIFY frameBusyChanged)
    Q_PROPERTY(QString decoder READ decoder NOTIFY changed)
    Q_PROPERTY(double markA READ markA NOTIFY selectionChanged)
    Q_PROPERTY(double markB READ markB NOTIFY selectionChanged)
    Q_PROPERTY(bool looping READ looping NOTIFY selectionChanged)
    Q_PROPERTY(QString precisionError READ precisionError NOTIFY selectionChanged)
    Q_PROPERTY(double playbackSpeed READ playbackSpeed NOTIFY controlsChanged)
    Q_PROPERTY(int soundLevel READ soundLevel NOTIFY controlsChanged)
    Q_PROPERTY(bool muted READ muted NOTIFY controlsChanged)
    Q_PROPERTY(int drops READ drops NOTIFY changed)
    Q_PROPERTY(int decoderDrops READ decoderDrops NOTIFY changed)

public:
    Player();
    QString source() const { return m_path; }
    QString name() const;
    QString videoInfo() const { return m_videoInfo; }
    int audioStream() const { return m_audioStream; }
    Q_INVOKABLE static QString previewKey(const QString &path);
    double position() const { return m_position; }
    double displayPosition() const { return m_target < 0 ? m_position : m_target; }
    double duration() const { return m_duration; }
    bool paused() const { return m_paused; }
    bool busy() const { return m_loading || m_seeking; }
    double markA() const { return m_a; }
    double markB() const { return m_b; }
    bool looping() const { return m_looping; }
    QString precisionError() const { return m_precisionError; }
    double playbackSpeed() const { return m_speed; }
    int soundLevel() const { return m_volume; }
    bool muted() const { return m_muted; }
    QString decoder() const { return m_decoder; }
    int drops() const { return m_drops; }
    int decoderDrops() const { return m_decoderDrops; }

    Q_INVOKABLE void open(const QString &path, double start = 0.0, bool paused = false);
    Q_INVOKABLE void clear();
    Q_INVOKABLE void jump(double seconds);
    Q_INVOKABLE void toggle();
    Q_INVOKABLE void step(bool forward);
    Q_INVOKABLE void mark(bool end, bool toEnd = false);
    Q_INVOKABLE void moveMark(bool end, double seconds);
    Q_INVOKABLE void resetSelection();
    Q_INVOKABLE void toggleLoop();
    Q_INVOKABLE void restorePreview(int volume, bool mute, double speed);
    Q_INVOKABLE void setSpeed(double rate);
    Q_INVOKABLE void setVolume(int level);
    Q_INVOKABLE void adjustVolume(int delta);
    Q_INVOKABLE void toggleMute();
    Q_INVOKABLE QVariantMap snapshot();
    static QString defaultClips();
    Q_INVOKABLE bool prepareClips();
    Q_INVOKABLE QVariantMap exportTracks();
    bool frameBusy() const { return m_saving || !m_frame.isNull(); }
    Q_INVOKABLE void captureFrame();
    Q_INVOKABLE void saveFrame(const QString &directory, bool png);
    void shutdown();
    Q_INVOKABLE QString localPath(const QUrl &url) const;
    Q_INVOKABLE QUrl folderUrl(const QString &path) const;
    Q_INVOKABLE bool isDirectory(const QString &path) const;
    Q_INVOKABLE bool showFolder(const QString &path) const;

signals:
    void videoInfoChanged();
    void changed();
    void fileReset();
    void frameBusyChanged();
    void frameReady();
    void frameSaved(QString message);
    void controlsChanged();
    void volumeEdited(int level);
    void muteEdited(bool mute);
    void speedEdited(double speed);
    void selectionChanged();
    void problem(QString description);
    void initialized();
    void reachedEnd();

private:
    void completed();
    void stopLoop();
    void resetSeek(bool fileChanged = true);
    void sendSeek();
    void beginSeek();
    QImage m_frame;
    QString m_frameName;
    double m_target = -1;
    double m_inflight = -1;
    bool m_seekStarted = false;
    bool m_saving = false;
    QThreadPool m_writers;
    QString checkPrecision();
    void observe(const QString &key, const QVariant &value);
    void fail(const QString &description);
    QString m_path;
    QString m_videoInfo;
    int m_audioStream = -1;
    enum class Moving { None, A, B };
    Moving m_moving = Moving::None;
    QString m_decoder;
    QString m_precisionError;
    double m_a = -1;
    double m_b = -1;
    double m_speed = 1;
    int m_volume = 100;
    bool m_muted = false;
    bool m_looping = false;
    bool m_stepping = false;
    bool m_holdEnd = false;
    double m_duration = 0;
    double m_position = 0;
    int m_drops = 0;
    int m_decoderDrops = 0;
    bool m_paused = false;
    bool m_loading = false;
    bool m_seeking = false;
    bool m_loaded = false;
    bool m_ready = false;
    quint64 m_generation = 0;
    quint64 m_seekId = 0;
};
