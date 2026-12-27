#pragma once
#include <QGuiApplication>
#include <QPointer>
#include <QQuickWindow>
#include <QTimer>

class QQmlEngine;
void installPreviews(QQmlEngine &engine);

class MacApplication final : public QGuiApplication {
public:
    using QGuiApplication::QGuiApplication;
    void attach(QQuickWindow *window);

protected:
    bool event(QEvent *event) override;

private:
    QPointer<QQuickWindow> m_window;
    QVariantList m_urls;
    QTimer m_batch;
};
