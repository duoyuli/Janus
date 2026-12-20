import AppKit
import Observation
import SwiftUI

/// The app. The executable `Janus` (`Sources/Janus/main.swift`) only runs it, so the tests build
/// this library once instead of the whole app a second time for testing.
package struct JanusApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    package init() {
        // The window opens at every launch. AppKit's saved state ($TMPDIR/<bundle id>.savedState)
        // would restore what was open at the last quit: after quitting from the menu bar with the
        // window closed, or after any other process with the same bundle id (a test build) quit,
        // Janus would start with only its menu bar icon. The window's size and place come from its
        // frame autosave, not from this state.
        UserDefaults.standard.register(defaults: ["ApplePersistenceIgnoreState": true])
    }

    package var body: some Scene {
        Window("Janus", id: "main") {
            RootView(model: delegate.model)
                .environment(\.locale, L.locale)
                // Every digit the same width: columns of numbers line up, and a count or a timer
                // that ticks does not make its line shift.
                .monospacedDigit()
                .windowRoot(least: CGSize(width: 980, height: 640))
        }
        .defaultSize(width: 1320, height: 860)
        .commands { JanusCommands(model: delegate.model) }

        // Janus stays in the menu bar, next to the clock and battery; the Dock icon and the app's
        // menus show only while one of its windows is open (see `AppDelegate.followWindows`).
        // Settings are a panel over the main window (⌘,), not a window of their own.
        // Not while a test drives the app: each instance would add its own (`QuietWindows`).
        MenuBarExtra(isInserted: .constant(!QuietWindows.on)) {
            StatusMenu(model: delegate.model)
                .environment(\.locale, L.locale)
        } label: {
            MenuBarLabel(model: delegate.model)
        }
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let model = AppModel()

    func applicationDidFinishLaunching(_ notification: Notification) {
        // The appearance chosen in settings outlives the session; the window opens at launch, so
        // start with the Dock icon and the menus.
        Appearance.saved.apply()
        // Driven by a test, it stays out of the person's way instead (`QuietWindows`).
        if QuietWindows.on {
            QuietWindows.install()
        } else {
            NSApp.setActivationPolicy(.regular)
            followWindows()
            NSApp.activate(ignoringOtherApps: true)
        }
        Task { await model.start() }
        Updater.shared.onQuit = { [weak model] in model?.backend.stop() }
        // An automatic update waits until the server has no run at work. Not connected yet counts as busy.
        Updater.shared.isBusy = { [weak model] in await model?.store?.runsAtWork() ?? true }
        // A test drives the app through snapshot commands; it does not ask GitHub for releases.
        if !Snapshots.active { Updater.shared.start() }
        Snapshots.start(model)
        // Killed rather than quit (kill, Ctrl-C in a terminal): still stop the server it started.
        for sig in [SIGTERM, SIGINT] {
            signal(sig, SIG_IGN)
            let src = DispatchSource.makeSignalSource(signal: sig, queue: .main)
            src.setEventHandler { [model] in
                MainActor.assumeIsolated { model.backend.stop() }
                exit(0)
            }
            src.resume()
            signals.append(src)
        }
    }

    private var signals: [DispatchSourceSignal] = []
    private var windowObservers: [NSObjectProtocol] = []

    /// While a Janus window is open, Janus is a regular app (Dock icon, its menus in the menu bar);
    /// once the last one closes it only keeps its menu bar icon. The menu bar icon's own window
    /// cannot become main, so it does not count.
    private func followWindows() {
        let center = NotificationCenter.default
        let update: @Sendable (Notification) -> Void = { note in
            MainActor.assumeIsolated {
                let closing = note.name == NSWindow.willCloseNotification ? note.object as? NSWindow : nil
                let open = NSApp.windows.contains { $0 !== closing && $0.isVisible && $0.canBecomeMain }
                let policy: NSApplication.ActivationPolicy = open ? .regular : .accessory
                guard NSApp.activationPolicy() != policy else { return }
                NSApp.setActivationPolicy(policy)
                if open { NSApp.activate(ignoringOtherApps: true) }
            }
        }
        for name in [NSWindow.didBecomeKeyNotification, NSWindow.willCloseNotification] {
            windowObservers.append(center.addObserver(forName: name, object: nil, queue: .main, using: update))
        }
    }

    /// Closing the window keeps Janus in the menu bar; it quits from there (or ⌘Q).
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        // Quitting stops the server the app started; its running runs become interrupted and can be
        // resumed later. A server the app found running (the launchd service) keeps going.
        // Installing an update: the person already agreed to quit.
        guard !Updater.shared.quitting, model.backend.owned, let s = model.store else {
            model.backend.stop()
            return .terminateNow
        }
        Task { @MainActor in
            let quit = await s.mayQuit {
                confirm(L.text("退出 Janus？"), L.text("还有任务或对话在跑。退出会中断它们；下次打开 Janus 时，任务自动接着做。"), ok: L.text("退出"))
            }
            if quit { self.model.backend.stop() }
            sender.reply(toApplicationShouldTerminate: quit)
        }
        return .terminateLater
    }
}
