import AppKit
import JanusBase
import SwiftUI

/// The menu bar icon carries the number of things waiting on the person, so there is no need to
/// open the window to check on runs that are just working. The mark is the app icon's gate, drawn
/// as a template image so the menu bar tints it in either appearance.
package struct MenuBarLabel: View {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    package init(model: AppModel) {
        self.model = model
    }

    package var body: some View {
        let n = model.store?.inbox.pending.count ?? 0
        HStack(spacing: 3) {
            Image(nsImage: MenuBarMark.image)
                .frame(width: 16, height: 16)
            if n > 0 { Text("\(n)") }
        }
        .accessibilityLabel(n > 0 ? L.text("Janus，\(n) 件待处理") : "Janus")
        // The label lives as long as the app, so it is where a notification click finds a way
        // to open the window.
        .onAppear {
            model.services.notifier.onOpen = { run, owner in
                openWindow(id: "main")
                model.services.effects.activate()
                model.stores?.endTour()
                model.store?.open(.record(run, owner))
            }
            model.services.notifier.shown = { model.stores?.runInView }
            model.services.notifier.onFront = {
                guard let store = model.store else { return }
                Task { await store.inbox.see(store) }
            }
        }
    }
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

/// The menu under Janus's menu bar icon: the way back to the window, and what the Dock and the
/// app menu used to offer.
package struct StatusMenu: View {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    package init(model: AppModel) {
        self.model = model
    }

    package var body: some View {
        let store = model.store
        let waiting = store?.inbox.pending.count ?? 0
        let active = store?.working.count ?? 0
        Button(waiting > 0 ? L.text("收件箱：\(waiting) 件待处理") : L.text("收件箱：没有待处理")) { show(); store?.open(.inbox) }.disabled(store == nil)
        Button(L.text("打开 Janus")) { show() }
        if active > 0 { Text(L.text("\(active) 件事在干活")) }
        Divider()
        Button(L.text("新建")) { show(); store?.open(.start(.anywhere)) }.disabled(store == nil)
        Button(L.text("新建临时对话")) { show(); store?.open(.start(.loose)) }.disabled(store == nil)
        Button(L.text("设置…")) { show(); store?.openSettings(store?.settingsTab ?? .general) }.disabled(store == nil)
        Button(L.text("检查更新…")) { show(); store?.openSettings(.updates); Task { await model.services.updater.check() } }
        Button(L.text("打开日志")) { model.openLogs() }
        Divider()
        Button(L.text("退出 Janus")) { NSApp.terminate(nil) }.keyboardShortcut("q")
    }

    private func show() {
        openWindow(id: "main")
        model.services.effects.activate()
    }
}
