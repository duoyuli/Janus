import AppKit
import SwiftUI

/// A view in a window that never comes on screen: SwiftUI, AppKit and Core Animation lay it out and take its changes as they do in the app. What the
/// window server and the graphics processor do to show it is not in it: that is seen only in the app on a screen.
@MainActor final class Stage {
    private let window: NSWindow
    private let host: NSHostingView<AnyView>

    init(_ view: some View = EmptyView(), width: CGFloat = 760, height: CGFloat = 800) {
        window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: width, height: height), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        host = NSHostingView(rootView: AnyView(view))
        host.sizingOptions = []
        window.contentView = host
        settle()
    }

    /// One frame of it, with `view` in place of what it showed.
    func show(_ view: some View) {
        host.rootView = AnyView(view)
        frame()
    }

    func frame() {
        host.layoutSubtreeIfNeeded()
        CATransaction.flush()
    }

    /// Frames until what the view reads and does as it appears is done.
    func settle(_ frames: Int = 20) {
        for _ in 0..<frames {
            frame()
            RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.005))
        }
    }

    /// Frames until `done`, with nothing waited for in between.
    func wait(_ done: () -> Bool) {
        frame()
        while !done() {
            RunLoop.main.run(mode: .default, before: .distantPast)
            frame()
        }
    }

    /// Twenty frames from the top of its list down, each as far.
    func scrolling() -> () -> Void {
        func list(in view: NSView) -> NSScrollView? { view as? NSScrollView ?? view.subviews.lazy.compactMap(list).first }
        guard let list = list(in: host), let all = list.documentView?.frame.height else { fatalError("nothing to scroll") }
        let clip = list.contentView, frames = 20
        let step = min(120, (all - clip.bounds.height) / CGFloat(frames))
        precondition(step > 10, "\(all) points are too few to scroll")
        return {
            for n in 0...frames {
                clip.setBoundsOrigin(CGPoint(x: 0, y: CGFloat(n) * step))
                list.reflectScrolledClipView(clip)
                self.frame()
            }
        }
    }
}
