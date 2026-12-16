import AppKit
import SwiftUI

/// How far a picture shown large zooms, as `NSScrollView` magnifications of the picture at its
/// size in points: from the whole picture in view (`fit`) up to four screen points for each of its
/// pixels (`most`), which is enough to read a screenshot's smallest text.
struct ImageZoom: Equatable {
    /// The most room the large picture takes, as before it could zoom: a smaller one is shown at
    /// its own size, a larger one scaled down to fit.
    static let room = CGSize(width: 720, height: 560)
    /// What one ⌘+ multiplies by, and one ⌘- divides by.
    static let step: CGFloat = 1.5

    /// The picture's size in points.
    let size: CGSize
    /// The whole picture in view, and never larger than its own size.
    let fit: CGFloat
    /// The closest it goes.
    let most: CGFloat

    init(points: CGSize, pixels: CGSize, room: CGSize = Self.room) {
        size = points
        guard points.width > 0, points.height > 0 else { fit = 1; most = 1; return }
        fit = min(1, room.width / points.width, room.height / points.height)
        let perPoint = pixels.width > 0 ? pixels.width / points.width : 1
        most = max(4 * perPoint, 2 * fit)
    }

    init(_ image: NSImage) {
        let rep = image.representations.first
        self.init(points: image.size, pixels: CGSize(width: rep?.pixelsWide ?? 0, height: rep?.pixelsHigh ?? 0))
    }

    /// The view's size: the picture at `fit`, which is what the popover shows.
    var frame: CGSize { CGSize(width: (size.width * fit).rounded(), height: (size.height * fit).rounded()) }

    /// Whether `m` shows the whole picture (a hair over counts: magnifications are rounded).
    func fits(_ m: CGFloat) -> Bool { m <= fit * 1.01 }

    /// Within the range.
    func clamp(_ m: CGFloat) -> CGFloat { min(most, max(fit, m)) }

    /// One ⌘+ from `m`.
    func zoomIn(_ m: CGFloat) -> CGFloat { clamp(m * Self.step) }

    /// One ⌘- from `m`; close to the whole picture is the whole picture.
    func zoomOut(_ m: CGFloat) -> CGFloat { let next = clamp(m / Self.step); return fits(next) ? fit : next }

    /// Where a double-click (or a two-finger double-tap) goes from `m`: back to the whole picture
    /// when zoomed in, otherwise in to the picture's own size, or twice the fit when that is
    /// closer than its own size.
    func toggled(_ m: CGFloat) -> CGFloat { fits(m) ? clamp(max(1, 2 * fit)) : fit }
}

/// Which thumbnail's picture shows large (`AppStore.largeImage`).
enum LargeImageKey: Hashable {
    /// A picture read from the service, by its address.
    case served(String)
    /// An image about to be sent (`PastedImage.id`).
    case attachment(UUID)
}

extension View {
    /// `image` large in a popover below this thumbnail while `shown` names `key`; a click sets it
    /// (`shown.wrappedValue = key`), and a click outside or Esc clears it.
    func largeImage(_ image: NSImage?, key: LargeImageKey, shown: Binding<LargeImageKey?>) -> some View {
        popover(isPresented: Binding(get: { shown.wrappedValue == key && image != nil },
                                     set: { if !$0, shown.wrappedValue == key { shown.wrappedValue = nil } })) {
            if let image { LargeImage(image: image) }
        }
    }
}

/// A picture shown large in a popover, after a click on its thumbnail: the whole picture first,
/// then a pinch, a two-finger double-tap, a double-click or ⌘+ ⌘- ⌘0 zoom it, and two-finger
/// scrolling or the wheel move about it.
struct LargeImage: View {
    let image: NSImage
    var body: some View {
        let zoom = ImageZoom(image)
        ZoomingImage(image: image, zoom: zoom).frame(width: zoom.frame.width, height: zoom.frame.height).padding(8)
    }
}

private struct ZoomingImage: NSViewRepresentable {
    let image: NSImage
    let zoom: ImageZoom
    func makeNSView(context: Context) -> ZoomScrollView { ZoomScrollView(image: image, zoom: zoom) }
    func updateNSView(_ view: ZoomScrollView, context: Context) {}
}

/// `LargeImage`'s scroll view: AppKit's own magnification does the pinch around the fingers, the
/// bounce back past either end and the scrolling about; this adds the double-click, the two-finger
/// double-tap and the keys, and keeps a picture smaller than the view in its middle.
final class ZoomScrollView: NSScrollView {
    let zoom: ImageZoom
    /// Where the zoom under way is going: a key pressed again before it gets there steps on from
    /// it, not from where the animation is, so quick presses are not lost.
    private var going: CGFloat?

    init(image: NSImage, zoom: ImageZoom) {
        self.zoom = zoom
        super.init(frame: NSRect(origin: .zero, size: zoom.frame))
        contentView = CenteringClipView()
        documentView = PictureView(image: image, size: zoom.size)
        drawsBackground = false
        contentView.drawsBackground = false
        hasHorizontalScroller = true
        hasVerticalScroller = true
        autohidesScrollers = true
        allowsMagnification = true
        minMagnification = zoom.fit
        maxMagnification = zoom.most
        magnification = zoom.fit
        setAccessibilityLabel(L.text("大图"))
    }

    @available(*, unavailable) required init?(coder: NSCoder) { nil }

    /// The keys work as soon as the picture shows, without a click on it first: they come to
    /// `performKeyEquivalent` in the key window, whatever has the focus there, so Esc still closes
    /// the popover as before.
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard let window else { return }
        DispatchQueue.main.async { window.makeKey() }
    }

    /// The picture shown large in a visible window, if one is: what the 「显示」 menu's zoom
    /// commands act on.
    static var shown: ZoomScrollView? {
        func find(_ v: NSView) -> ZoomScrollView? { (v as? ZoomScrollView) ?? v.subviews.lazy.compactMap(find).first }
        return NSApp.windows.filter(\.isVisible).lazy.compactMap { $0.contentView.flatMap(find) }.first
    }

    /// One ⌘+, one ⌘-, or ⌘0 back to the whole picture.
    enum Step { case zoomIn, zoomOut, whole }

    func step(_ s: Step) {
        let from = going ?? magnification
        switch s {
        case .zoomIn: zoom(to: zoom.zoomIn(from))
        case .zoomOut: zoom(to: zoom.zoomOut(from))
        case .whole: zoom(to: zoom.fit)
        }
    }

    /// ⌘+ (also ⌘= without Shift), ⌘- and ⌘0 while the popover has the keys; the 「显示」 menu
    /// has the same commands for when it does not.
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard event.modifierFlags.intersection([.command, .option, .control]) == .command,
              let s = Self.steps[event.charactersIgnoringModifiers ?? ""] else { return super.performKeyEquivalent(with: event) }
        step(s)
        return true
    }

    private static let steps: [String: Step] = ["=": .zoomIn, "+": .zoomIn, "-": .zoomOut, "0": .whole]

    /// The trackpad's two-finger double-tap: the same as a double-click there.
    override func smartMagnify(with event: NSEvent) { toggle(at: event.locationInWindow) }

    /// Between the whole picture and zoomed in on the point clicked (in window coordinates).
    func toggle(at point: NSPoint) {
        zoom(to: zoom.toggled(magnification), at: contentView.convert(point, from: nil))
    }

    /// To `m`, keeping `point` (in the clip view's coordinates; the middle of what shows when not
    /// given) where it is on screen.
    private func zoom(to m: CGFloat, at point: NSPoint? = nil) {
        let at = point ?? NSPoint(x: contentView.bounds.midX, y: contentView.bounds.midY)
        going = m
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.2
            animator().setMagnification(m, centeredAt: at)
        } completionHandler: { [weak self] in
            if self?.going == m { self?.going = nil }
        }
    }
}

/// Keeps a document smaller than the view in its middle; AppKit pins it to a corner.
private final class CenteringClipView: NSClipView {
    override func constrainBoundsRect(_ proposed: NSRect) -> NSRect {
        var r = super.constrainBoundsRect(proposed)
        guard let doc = documentView?.frame else { return r }
        if r.width > doc.width { r.origin.x = doc.midX - r.width / 2 }
        if r.height > doc.height { r.origin.y = doc.midY - r.height / 2 }
        return r
    }
}

/// The picture at its size in points, drawn again at each magnification; a double-click on it
/// zooms in there or back out.
private final class PictureView: NSView {
    let image: NSImage

    init(image: NSImage, size: CGSize) {
        self.image = image
        super.init(frame: NSRect(origin: .zero, size: size))
        setAccessibilityElement(true)
        setAccessibilityRole(.image)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { nil }

    override func draw(_ dirtyRect: NSRect) { image.draw(in: bounds) }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 2, let scroll = enclosingScrollView as? ZoomScrollView { scroll.toggle(at: event.locationInWindow) }
        else { super.mouseDown(with: event) }
    }
}
