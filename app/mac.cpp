#include "mac.h"
#include <QFileOpenEvent>
#include <utility>

void MacApplication::attach(QQuickWindow *window) {
    m_window = window;
    m_batch.setSingleShot(true);
    connect(&m_batch, &QTimer::timeout, this, [this] {
        if (!m_window || m_urls.isEmpty()) return;
        // The same batch may arrive before the initial database restore or
        // while an export confirmation dialog has frozen a selection.
        if (!m_window->property("settingsReady").toBool() || m_window->property("blocked").toBool()) {
            m_batch.start(150);
            return;
        }
        const auto urls = std::exchange(m_urls, {});
        QMetaObject::invokeMethod(m_window, "acceptFiles", Q_ARG(QVariant, QVariant(urls)));
    });
    if (!m_urls.isEmpty()) m_batch.start(50);
}

bool MacApplication::event(QEvent *event) {
    if (event->type() == QEvent::FileOpen) {
        const QUrl url = static_cast<QFileOpenEvent *>(event)->url();
        if (!url.isLocalFile()) return false;
        m_urls.append(url);
        if (m_window) m_batch.start(50);
        return true;
    }
    // Route Command-Q through the same pending-job dialog as a window close.
    if (event->type() == QEvent::Quit && m_window && m_window->property("hasWork").toBool()) {
        event->ignore();
        m_window->close();
        return true;
    }
    return QGuiApplication::event(event);
}
