#pragma once

#include <QProcess>
#include <qt_windows.h>

inline void configurePreviewProcess(QProcess &process) {
    process.setCreateProcessArgumentsModifier([](QProcess::CreateProcessArguments *args) {
        args->flags |= CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS;
    });
}
