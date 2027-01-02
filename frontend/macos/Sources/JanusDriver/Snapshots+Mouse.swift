import AppKit
import JanusBase
import JanusDesign

/// The mouse of an app a test drives: a click or a right click (two fingers pressed down) at a place
/// in the main window, handed to the window that is there, so what covers a button, holds it back (a
/// sheet) or takes a press for dragging the window shows here as it does for the person. Made here
/// because the window server sends the driver's windows none (`QuietWindows`).
extension Snapshots {
    /// `x,y` in points from the top left of the main window, from its right or bottom edge when
    /// negative: the window there (the sheet where it covers the main one), and where that is in it.
    func aimed(_ arg: String, in window: NSWindow? = nil) -> (window: NSWindow, at: NSPoint)? {
        let p = arg.split(separator: ",").compactMap { Double($0) }
        guard p.count == 2, let main = window ?? NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain && !$0.isSheet }) else { return nil }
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
        let aims = places.compactMap { aimed($0) }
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

    /// Presses and lets go at `x,y` with ⇧ held. Through the app's own queue: what a click does with a
    /// key held is read off the event the app is at (`NSApp.currentEvent`).
    func shiftClick(at arg: String) async {
        guard let (window, at) = aimed(arg) else { return }
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            guard let e = NSEvent.mouseEvent(with: type, location: at, modifierFlags: .shift, timestamp: ProcessInfo.processInfo.systemUptime,
                                             windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else { return }
            NSApp.postEvent(e, atStart: false)
        }
        try? await Task.sleep(for: .milliseconds(200))
    }

    /// The pointer comes to rest at `x,y`, or on the conversation's row of that id (`row:<id>`): what shows under
    /// the pointer does. The window server tells those who track it; here they are told one by one.
    func point(at arg: String) {
        guard let (window, at) = arg.hasPrefix("row:") ? aimed(row: Int(arg.dropFirst(4)) ?? 0) : aimed(arg), let content = window.contentView else { return }
        func event(_ type: NSEvent.EventType, _ area: NSTrackingArea) -> NSEvent? {
            NSEvent.enterExitEvent(with: type, location: at, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                   windowNumber: window.windowNumber, context: nil, eventNumber: 0, trackingNumber: unsafeBitCast(area, to: Int.self), userData: nil)
        }
        // What hears the pointer looks where it is as it comes in, and lets go as it leaves.
        func tell(_ v: NSView) {
            // AppKit asks a view for what it tracks only in a window that takes the pointer, which a driven one does not.
            if window.ignoresMouseEvents, v is PointerView { v.updateTrackingAreas() }
            for a in v.trackingAreas where a.options.contains(.mouseEnteredAndExited) {
                guard let owner = a.owner as? NSResponder, let out = event(.mouseExited, a), let back = event(.mouseEntered, a) else { continue }
                owner.mouseExited(with: out)
                if v.convert(a.options.contains(.inVisibleRect) ? v.visibleRect : a.rect, to: nil).contains(at) { owner.mouseEntered(with: back) }
            }
            v.subviews.forEach(tell)
        }
        tell(content)
    }

    /// The middle of a row of the conversation on screen, in the main window.
    private func aimed(row id: Int) -> (window: NSWindow, at: NSPoint)? {
        guard let down = probes.middle(row: id), let main = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain && !$0.isSheet }), let content = main.contentView else { return nil }
        var hit = content.hitTest(NSPoint(x: content.bounds.width * 0.45, y: content.bounds.height * 0.5))
        while let v = hit, !(v is NSScrollView) { hit = v.superview }
        guard let all = (hit as? NSScrollView)?.documentView else { return nil }
        return (main, all.convert(NSPoint(x: all.bounds.midX, y: all.isFlipped ? down : all.bounds.height - down), to: nil))
    }

    /// A key pressed in the main window, no text having the cursor (`keys` names them), as the keyboard's come:
    /// first to what the page has a shortcut for, then through the app. The window's own undoing stands in for
    /// the Edit menu, which acts on the key window, and a driven app has none.
    func key(_ name: String, dragging: Bool) {
        let keys: [String: (code: UInt16, text: String, with: NSEvent.ModifierFlags)] = [
            "option-up": (126, "\u{F700}", [.option, .function, .numericPad]), "option-down": (125, "\u{F701}", [.option, .function, .numericPad]),
            "up": (126, "\u{F700}", [.function, .numericPad]), "escape": (53, "\u{1b}", []),
            "command-a": (0, "a", .command), "command-z": (6, "z", .command), "command-shift-z": (6, "z", [.command, .shift]),
        ]
        guard let key = keys[name], let main = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain && !$0.isSheet }),
              let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: key.with, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: main.windowNumber,
                                       context: nil, characters: key.text, charactersIgnoringModifiers: key.text, isARepeat: false, keyCode: key.code) else { return }
        // While a project is dragged Esc is the drag's, which hears of it from the app.
        if key.with.contains(.command) || (name == "escape" && !dragging), main.performKeyEquivalent(with: e) { return }
        switch name {
        case "command-z": if main.undoManager?.canUndo == true { main.undoManager?.undo() }
        case "command-shift-z": if main.undoManager?.canRedo == true { main.undoManager?.redo() }
        default: NSApp.sendEvent(e)
        }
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
