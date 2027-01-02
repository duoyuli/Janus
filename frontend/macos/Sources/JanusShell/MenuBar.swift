import AppKit
import JanusBase
import Observation

/// Janus in the menu bar: the number of things waiting on the person, so there is no need to open the window to check on
/// runs that are just working, and under it the way back to the window and what is of use with no window open. The mark is
/// the app icon's gate, drawn as a template image so the menu bar tints it in either appearance.
///
/// AppKit's own item, not SwiftUI's `MenuBarExtra`: that one is drawn again, the window server waited for, whenever
/// anything the app's menus read has changed, which took half of the time it took to open a panel.
@MainActor package final class MenuBarIcon: NSObject, NSMenuDelegate {
    private let model: AppModel
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)

    package init(model: AppModel) {
        self.model = model
        super.init()
        let menu = NSMenu()
        menu.delegate = self
        item.menu = menu
        item.button?.image = MenuBarMark.image
        item.button?.imagePosition = .imageLeading
        count()
    }

    /// The number beside the mark, now and after each change of it.
    private func count() {
        let (title, words) = withObservationTracking {
            let n = model.store?.inbox.pending.count ?? 0
            return n > 0 ? ("\(n)", L.text("Janus，\(n) 件待处理")) : ("", "Janus")
        } onChange: { [weak self] in Task { @MainActor in self?.count() } }
        guard let button = item.button, button.accessibilityLabel() != words else { return }
        button.title = title
        button.setAccessibilityLabel(words)
    }

    /// Made as it opens, of what is so then.
    package func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        menu.autoenablesItems = false
        let store = model.store, waiting = store?.inbox.pending.count ?? 0, active = store?.working.count ?? 0
        func add(_ title: String, key: String = "", enabled: Bool = true, _ act: Selector?) {
            let item = menu.addItem(withTitle: title, action: act, keyEquivalent: key)
            (item.target, item.isEnabled) = (self, enabled)
        }
        add(waiting > 0 ? L.text("收件箱：\(waiting) 件待处理") : L.text("收件箱：没有待处理"), enabled: store != nil, #selector(inbox))
        add(L.text("打开 Janus"), #selector(show))
        if active > 0 { add(L.text("\(active) 件事在干活"), enabled: false, nil) }
        menu.addItem(.separator())
        add(L.text("检查更新…"), enabled: store != nil, #selector(update))
        add(L.text("退出 Janus"), key: "q", #selector(quit))
    }

    @objc private func show() {
        model.openWindow()
        model.services.effects.activate()
    }

    @objc private func inbox() {
        show()
        model.store?.open(.inbox)
    }

    @objc private func update() {
        show()
        model.store?.checkForUpdates()
    }

    @objc private func quit() { NSApp.terminate(nil) }
}

/// Janus's gate as a menu bar template image: an arch with a seam and two eyes, the same mark as
/// the app icon (frontend/macos/scripts/make-icon.swift).
enum MenuBarMark {
    static let image: NSImage = {
        let side: CGFloat = 18
        let img = NSImage(size: NSSize(width: side, height: side), flipped: true) { rect in
            let s = rect.width
            let cx = s / 2
            let w = s * 0.76, h = s * 0.82, r = w / 2
            let bottom = s * 0.92, top = bottom - h, spring = top + r
            let k: CGFloat = 0.5522847498
            let p = NSBezierPath()
            p.move(to: NSPoint(x: cx - r, y: bottom))
            p.line(to: NSPoint(x: cx - r, y: spring))
            p.curve(to: NSPoint(x: cx, y: top),
                    controlPoint1: NSPoint(x: cx - r, y: spring - r * k),
                    controlPoint2: NSPoint(x: cx - r * k, y: top))
            p.curve(to: NSPoint(x: cx + r, y: spring),
                    controlPoint1: NSPoint(x: cx + r * k, y: top),
                    controlPoint2: NSPoint(x: cx + r, y: spring - r * k))
            p.line(to: NSPoint(x: cx + r, y: bottom))
            p.close()
            let eyeR = s * 0.09 * 0.76
            let eyeY = top + h * 0.40
            for dx in [-1.0, 1.0] {
                p.append(NSBezierPath(ovalIn: NSRect(x: cx + CGFloat(dx) * s * 0.16 - eyeR, y: eyeY - eyeR, width: eyeR * 2, height: eyeR * 2)))
            }
            let seamW = s * 0.030
            p.append(NSBezierPath(rect: NSRect(x: cx - seamW / 2, y: top + h * 0.03, width: seamW, height: h * 0.94)))
            p.windingRule = .evenOdd
            NSColor.black.setFill()
            p.fill()
            return true
        }
        img.isTemplate = true
        return img
    }()
}
