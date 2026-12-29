// Run inside a disposable host with a unique defaults domain. Never schedule
// a real update, access the user's library, or handle any signing credentials.
#include "../app/updates.h"
#include <QCoreApplication>
#include <QTimer>
#include <QVariant>
#include <cstdio>
#import <AppKit/AppKit.h>

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 2 || ![NSBundle.mainBundle.bundleIdentifier hasPrefix:@"org.framedeck.test."])
            return 2;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited];
        QCoreApplication app(argc,argv);
        QCoreApplication::setApplicationVersion(FRAMEDECK_VERSION);
        QObject window;
        window.setProperty("hasWork",false);
        MacUpdates updates(QString::fromLocal8Bit(argv[1]));
        updates.attach(&window);
        QTimer::singleShot(700, &app, [&] {
            const bool ok = updates.signedUpdates() && !updates.automatic() && !updates.downloads() &&
                            !updates.checking() && updates.status().isEmpty();
            std::puts(ok ? "PASS packaged Sparkle started with checks and downloads off" :
                           "FAIL updater startup or initial settings");
            app.exit(ok ? 0 : 1);
        });
        return app.exec();
    }
}
