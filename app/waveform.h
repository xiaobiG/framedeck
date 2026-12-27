#pragma once

#include <QObject>
#include <QThreadPool>
#include <QVariantList>
#include <atomic>

// One independent decode at a time. The editor only asks for as many peaks
// as fit on screen and never owns decoded PCM.
class Waveform final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool loading READ loading NOTIFY changed)
    Q_PROPERTY(bool available READ available NOTIFY changed)
    Q_PROPERTY(bool failed READ failed NOTIFY changed)
    Q_PROPERTY(double coverage READ coverage NOTIFY changed)
public:
    Waveform();
    ~Waveform() override;
    bool loading() const { return m_loading; }
    bool available() const { return !m_peaks.isEmpty(); }
    bool failed() const { return m_stream >= 0 && !loading() && !available(); }
#ifdef FRAMEDECK_SMOKE
    qsizetype peakCount() const { return m_peaks.size(); }
#endif
    double coverage() const;
    Q_INVOKABLE void load(const QString &file, int stream, double duration);
    Q_INVOKABLE QVariantList bars(double start, double end, int columns) const;

signals:
    void changed();

private:
    void decode(quint64 id, const QString &file, int stream, double duration, int stride);
    std::atomic<quint64> m_id{0};
    QThreadPool m_pool;
    QList<quint16> m_peaks;
    QString m_path;
    int m_stream = -1;
    int m_stride = 1;
    double m_duration = 0;
    bool m_loading = false;
};
