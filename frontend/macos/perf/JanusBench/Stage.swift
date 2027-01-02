import AppKit
import JanusDesign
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

    /// Else what it showed stays, and with it all that goes on in there, in the time of the cases after it.
    isolated deinit { window.contentView = nil }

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

    /// The pointer at rest in the middle of the window, for what tracks it there.
    private func point() {
        let at = NSPoint(x: host.bounds.midX, y: host.bounds.midY)
        func tell(_ view: NSView) {
            if let view = view as? PointerView, view.convert(view.visibleRect, to: nil).contains(at),
               let event = NSEvent.enterExitEvent(with: .mouseEntered, location: at, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                                  eventNumber: 0, trackingNumber: 0, userData: nil) { view.mouseEntered(with: event) }
            view.subviews.forEach(tell)
        }
        tell(host)
        settle()
    }

    /// Twenty frames from the top of its list down, each as far, with the pointer over it as a person's is.
    func scrolling() -> () -> Void {
        func list(in view: NSView) -> NSScrollView? { view as? NSScrollView ?? view.subviews.lazy.compactMap(list).first }
        guard let list = list(in: host), let all = list.documentView?.frame.height else { fatalError("nothing to scroll") }
        let clip = list.contentView, frames = 20
        let step = min(120, (all - clip.bounds.height) / CGFloat(frames))
        precondition(step > 10, "\(all) points are too few to scroll")
        point()
        return {
            for n in 0...frames {
                clip.setBoundsOrigin(CGPoint(x: 0, y: CGFloat(n) * step))
                list.reflectScrolledClipView(clip)
                self.frame()
                // What waits for the frame to be over.
                RunLoop.main.run(mode: .default, before: .distantPast)
            }
        }
    }
}
