import AppKit
import JanusBase

/// The mouse of an app a test drives: a click or a right click (two fingers pressed down) at a place
/// in the main window, handed to the window that is there, so what covers a button, holds it back (a
/// sheet) or takes a press for dragging the window shows here as it does for the person. Made here
/// because the window server sends the driver's windows none (`QuietWindows`).
// @project-doc docs/operations/20261217-macos_tests.md#seams
extension Snapshots {
    /// `x,y` in points from the top left of the main window, from its right or bottom edge when
    /// negative: the window there (the sheet where it covers the main one), and where that is in it.
    private func aimed(_ arg: String) -> (window: NSWindow, at: NSPoint)? {
        let p = arg.split(separator: ",").compactMap { Double($0) }
        guard p.count == 2, let main = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain && !$0.isSheet }) else { return nil }
        let size = main.frame.size
        let inMain = NSPoint(x: p[0] < 0 ? size.width + p[0] : p[0], y: p[1] < 0 ? -p[1] : size.height - p[1])
        let screen = main.convertPoint(toScreen: inMain)
        if let sheet = main.attachedSheet, sheet.frame.contains(screen) { return (sheet, sheet.convertPoint(fromScreen: screen)) }
        return (main, inMain)
    }

    private func send(_ type: NSEvent.EventType, _ window: NSWindow, _ at: NSPoint, clicks: Int = 1) {
        guard let e = NSEvent.mouseEvent(with: type, location: at, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                         windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1) else { return }
        window.sendEvent(e)
    }

    /// Presses and lets go at `x,y`, `times` in a row.
    func click(at arg: String, times: Int = 1) {
        guard let (window, at) = aimed(arg) else { return }
        for n in 1...times {
            send(.leftMouseDown, window, at, clicks: n)
            send(.leftMouseUp, window, at, clicks: n)
        }
    }

    /// Presses with two fingers at `x,y`: the titles of the menu that opens (a separator is empty),
    /// which closes at once; none where none does. `choose` runs the item of that title.
    func rightClick(at arg: String, choose: String?) -> [String] {
        guard let (window, at) = aimed(arg) else { return [] }
        var titles: [String] = []
        let seen = NotificationCenter.default.addObserver(forName: NSMenu.didBeginTrackingNotification, object: nil, queue: nil) { note in
            MainActor.assumeIsolated {
                guard let menu = note.object as? NSMenu else { return }
                titles = menu.items.map(\.title)
                menu.cancelTrackingWithoutAnimation()
                if let choose, let i = menu.items.firstIndex(where: { $0.title == choose && $0.isEnabled }) { menu.performActionForItem(at: i) }
            }
        }
        defer { NotificationCenter.default.removeObserver(seen) }
        send(.rightMouseDown, window, at)
        send(.rightMouseUp, window, at)
        return titles
    }
}
