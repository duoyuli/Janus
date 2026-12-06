import AppKit
import ObjectiveC

/// A test drives the app (`Snapshots.active`) while the person keeps working: the app stays out of
/// their way. It never becomes active, has no Dock icon, menus or menu bar icon, and every window it
/// shows is fully transparent and lets the pointer through, while it lays out, draws and reacts as
/// on screen (`Snapshots` pictures it with `cacheDisplay`). `JANUS_E2E_VISIBLE` set shows it as
/// usual: to watch a test, and for the README's screenshots, which need the window server's picture.
// @project-doc docs/operations/20261206-test_layout.md#quiet_app
@MainActor
enum QuietWindows {
    /// Out of the person's way (see the type).
    static let on = Snapshots.active && ProcessInfo.processInfo.environment["JANUS_E2E_VISIBLE"].map(\.isEmpty) ?? true

    /// Before anything shows: no activation, and every window hidden before the main run loop
    /// commits what it draws. The observer runs before Core Animation's commit in the same pass
    /// (order 0 against its 2,000,000), so a window that came in during the pass never shows a
    /// frame; SwiftUI's windows come in through their own subclass's ordering, which an override of
    /// `NSWindow`'s methods would miss.
    static func install() {
        guard on else { return }
        // An accessory has no Dock icon or menus and is never activated here; a background-only
        // app (`.prohibited`) would not get its main window shown at all once it is in a bundle.
        NSApp.setActivationPolicy(.accessory)
        let hide = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 0) { _, _ in
            MainActor.assumeIsolated {
                for w in NSApp.windows where w.alphaValue != 0 || !w.ignoresMouseEvents {
                    w.alphaValue = 0
                    w.ignoresMouseEvents = true
                }
            }
        }
        CFRunLoopAddObserver(CFRunLoopGetMain(), hide, .commonModes)
        // A popover fades in by setting its window's alpha frame by frame: whatever sets it, it is 0.
        if let set = class_getInstanceMethod(NSWindow.self, #selector(setter: NSWindow.alphaValue)),
           let quiet = class_getInstanceMethod(NSWindow.self, #selector(NSWindow.janusQuietSetAlpha(_:))) {
            method_exchangeImplementations(set, quiet)
        }
    }

    /// Bring the app forward for the person (a click on the menu bar icon or a notification); not
    /// while a test drives it.
    static func activate() {
        if !on { NSApp.activate(ignoringOtherApps: true) }
    }
}

extension NSWindow {
    /// `alphaValue`'s setter once `QuietWindows.install` swapped them: the original, always with 0.
    @objc fileprivate func janusQuietSetAlpha(_ alpha: CGFloat) {
        janusQuietSetAlpha(0)
    }
}
