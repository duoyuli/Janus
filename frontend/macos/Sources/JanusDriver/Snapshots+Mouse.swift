import AppKit
import JanusBase

/// The mouse of an app a test drives: a click or a right click (two fingers pressed down) at a place
/// in the main window, handed to the window that is there, so what covers a button, holds it back (a
/// sheet) or takes a press for dragging the window shows here as it does for the person. Made here
/// because the window server sends the driver's windows none (`QuietWindows`).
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

    /// Presses at the first of `places`, goes on over the others and, unless `held`, lets go at the last, as a
    /// hand does: on the way there are steps in between.
    func drag(_ places: [String], held: Bool) async {
        let aims = places.compactMap(aimed)
        guard let window = aims.first?.window, aims.count > 1, aims.count == places.count else { return }
        send(.leftMouseDown, window, aims[0].at)
        for (a, b) in zip(aims, aims.dropFirst()) {
            for i in 1...8 {
                let t = CGFloat(i) / 8
                send(.leftMouseDragged, window, NSPoint(x: a.at.x + (b.at.x - a.at.x) * t, y: a.at.y + (b.at.y - a.at.y) * t))
                try? await Task.sleep(for: .milliseconds(20))
            }
        }
        if !held { send(.leftMouseUp, window, aims[aims.count - 1].at) }
    }

    /// Lets go at `x,y` of what a `drag … held` holds.
    func release(at arg: String) {
        if let (window, at) = aimed(arg) { send(.leftMouseUp, window, at) }
    }

    /// A key pressed in the main window, through the app as the keyboard's are: `option-up`, `option-down`, `escape`.
    func key(_ name: String) {
        let keys: [String: (code: UInt16, text: String, with: NSEvent.ModifierFlags)] = [
            "option-up": (126, "\u{F700}", [.option, .function, .numericPad]), "option-down": (125, "\u{F701}", [.option, .function, .numericPad]),
            "up": (126, "\u{F700}", [.function, .numericPad]), "escape": (53, "\u{1b}", []),
        ]
        guard let key = keys[name], let main = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain && !$0.isSheet }),
              let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: key.with, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: main.windowNumber,
                                       context: nil, characters: key.text, charactersIgnoringModifiers: key.text, isARepeat: false, keyCode: key.code) else { return }
        NSApp.sendEvent(e)
    }

    /// Presses with two fingers at `x,y`: the titles of the menu the view there answers with (a
    /// separator is empty), none where there is none. The view is asked for it as AppKit asks before it
    /// shows it; the menu itself never comes up, which would take the person's pointer and keyboard.
    /// `choose` runs the item of that title.
    func rightClick(at arg: String, choose: String?) -> [String] {
        guard let (window, at) = aimed(arg), let content = window.contentView,
              let e = NSEvent.mouseEvent(with: .rightMouseDown, location: at, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                         windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else { return [] }
        var view = content.superview?.hitTest(at) ?? content.hitTest(at)
        while let v = view {
            if let menu = v.menu(for: e) {
                menu.update()
                return run(menu, choose)
            }
            view = v.superview
        }
        return []
    }

    /// The titles of `menu`'s items, once the one titled `choose` ran.
    func run(_ menu: NSMenu, _ choose: String?) -> [String] {
        let titles = menu.items.map(\.title)
        if let choose, let i = menu.items.firstIndex(where: { $0.title == choose && $0.isEnabled }) { menu.performActionForItem(at: i) }
        return titles
    }
}
