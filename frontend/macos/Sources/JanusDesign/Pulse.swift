import AppKit
import SwiftUI

// What moves while someone is at work. Both move in Core Animation, not in SwiftUI: a frame redrawn
// by SwiftUI walks the whole window's display list. Both stand still under Reduce Motion.

/// A square of color that dims and comes back, `after` seconds into its turn.
package struct Blink: View {
    let color: Color
    var after: Double
    package init(color: Color, after: Double = 0) {
        self.color = color
        self.after = after
    }

    // Over a view of SwiftUI's own, never in its place: a lazy list with an `NSView` laid out in any one of its rows keeps none of
    // the rows that left, and makes them all again on the way back.
    package var body: some View { Color.clear.overlay(Blinking(color: color, after: after)) }
}

private struct Blinking: NSViewRepresentable {
    let color: Color
    let after: Double
    @Environment(\.accessibilityReduceMotion) private var still

    func makeNSView(context: Context) -> PulseView { PulseView() }

    func updateNSView(_ view: PulseView, context: Context) {
        view.show(.blink(after: after), NSColor(color), still: still)
    }
}

/// A band of light passing over a block of the timeline while it runs.
struct Sweep: NSViewRepresentable {
    let color: Color
    @Environment(\.accessibilityReduceMotion) private var still

    func makeNSView(context: Context) -> PulseView { PulseView() }

    func updateNSView(_ view: PulseView, context: Context) {
        view.show(.sweep, NSColor(color), still: still)
    }
}

package final class PulseView: NSView {
    enum Kind: Equatable { case blink(after: Double), sweep }

    private let paint = CAGradientLayer()
    private var kind = Kind.sweep
    private var color = NSColor.clear
    private var still = false

    init() {
        super.init(frame: .zero)
        layer = CALayer()
        wantsLayer = true
        paint.startPoint = CGPoint(x: 0, y: 0.5)
        paint.endPoint = CGPoint(x: 1, y: 0.5)
        layer?.addSublayer(paint)
        layer?.masksToBounds = true
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    func show(_ kind: Kind, _ color: NSColor, still: Bool) {
        (self.kind, self.color, self.still) = (kind, color, still)
        restart()
    }

    package override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        restart()
    }

    package override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        restart()
    }

    /// SwiftUI sizes the view without asking it to lay out: the layer follows here.
    package override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        paint.frame = bounds
        CATransaction.commit()
    }

    /// Clicks go to what the light passes over.
    package override func hitTest(_ point: NSPoint) -> NSView? { nil }

    private func restart() {
        var fill = color.cgColor
        effectiveAppearance.performAsCurrentDrawingAppearance { fill = color.cgColor }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        paint.removeAllAnimations()
        switch kind {
        case .blink(let after):
            paint.backgroundColor = fill
            guard !still, window != nil else { return }
            let a = CAKeyframeAnimation(keyPath: "opacity")
            a.values = [1, 0.25, 1, 1]
            a.keyTimes = [0, 0.3, 0.6, 1]
            a.duration = 1.6
            a.repeatCount = .infinity
            a.beginTime = CACurrentMediaTime() - 1.6 + after
            paint.add(a, forKey: "blink")
        case .sweep:
            let clear = fill.copy(alpha: 0) ?? fill
            paint.colors = [clear, fill.copy(alpha: 0.45) ?? fill, clear]
            paint.locations = [-1, -0.5, 0]
            guard !still, window != nil else { return }
            let a = CABasicAnimation(keyPath: "locations")
            a.fromValue = [-1, -0.5, 0]
            a.toValue = [1, 1.5, 2]
            a.duration = 1.8
            a.repeatCount = .infinity
            paint.add(a, forKey: "sweep")
        }
    }
}
