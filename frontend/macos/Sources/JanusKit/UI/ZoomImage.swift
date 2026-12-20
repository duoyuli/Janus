import AppKit
import ImageIO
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

    init(_ picture: LargePicture) {
        self.init(points: picture.points, pixels: CGSize(width: picture.image.width, height: picture.image.height))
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

    /// What a ⌘-wheel notch multiplies by, and a point of a trackpad's two-finger ⌘-scroll.
    static let notch: CGFloat = 1.15
    static let point: CGFloat = 1.01

    /// Where ⌘ and the wheel go from `m`: `up` notches of a mouse wheel, or points of two fingers
    /// on a trackpad (`precise`), away from the person zoom in.
    func wheeled(_ m: CGFloat, up: CGFloat, precise: Bool) -> CGFloat { clamp(m * pow(precise ? Self.point : Self.notch, up)) }

    /// Where a double-click (or a two-finger double-tap) goes from `m`: back to the whole picture
    /// when zoomed in, otherwise in to the picture's own size, or twice the fit when that is
    /// closer than its own size.
    func toggled(_ m: CGFloat) -> CGFloat { fits(m) ? clamp(max(1, 2 * fit)) : fit }
}

/// Which thumbnail's picture shows large (`AppStore.largeImage`): only the one clicked, though the
/// same picture can show in two places at once (a goal's in the run's header and in the lead's
/// first line).
struct LargeImageKey: Hashable {
    /// The thumbnail clicked.
    let place: UUID
    /// Its picture.
    let of: Picture

    enum Picture: Hashable {
        /// Read from the service, by its address.
        case served(String)
        /// About to be sent (`PastedImage.id`).
        case attachment(UUID)
        /// A picture in a Markdown document, by its path.
        case file(String)
    }
}

private struct ShownLargeKey: EnvironmentKey {
    static let defaultValue: Binding<LargeImageKey?>? = nil
}

/// `content` with the thumbnails in it able to show their pictures large (`AppStore.largeImage`):
/// the main window's pages and each document window. It reads which picture shows in its own body,
/// so the thumbnails below hear of every change (a document window's root is made only once).
struct LargeImages<Content: View>: View {
    let store: AppStore
    @ViewBuilder let content: Content
    var body: some View {
        let shown = store.largeImage
        content.environment(\.shownLarge, Binding(get: { shown }, set: { store.largeImage = $0 }))
    }
}

extension EnvironmentValues {
    /// Which picture shows large (`LargeImages`), for a thumbnail to set; given by the main window
    /// and the document windows. Without it, thumbnails do not open.
    var shownLarge: Binding<LargeImageKey?>? {
        get { self[ShownLargeKey.self] }
        set { self[ShownLargeKey.self] = newValue }
    }
}

/// A picture decoded whole to be shown large, held only by the popover showing it (`LargeImage`):
/// a 4000×3000 picture is 48 MB decoded, and kept by its thumbnail it stayed for as long as the
/// message did. Thumbnails hold a copy cut down to their size (`Thumbnails`).
struct LargePicture: @unchecked Sendable {
    /// The longest side decoded: zoomed in to four points a pixel, a larger picture is far beyond
    /// the screen anyway, and 8192 pixels square is already 256 MB.
    static let longest = 8192

    let image: CGImage
    /// Its size in points (`PictureHeader.points`), whatever size it was decoded at.
    let points: CGSize

    /// `data` decoded at once, turned as its orientation says; for a thread other than the main one.
    static func decode(_ data: Data) -> LargePicture? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil), let header = PictureHeader(source) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: min(header.longest, longest),
            kCGImageSourceShouldCacheImmediately: true,
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        return LargePicture(image: image, points: header.points)
    }
}

extension View {
    /// This view as a thumbnail: a click shows `picture`, read by `load`, large in a popover below
    /// it. It is read and decoded when it opens, and let go when it closes. A click outside or Esc
    /// closes it, and so does the thumbnail leaving the screen; while it is open the 「显示」 menu's
    /// zoom commands are on (`AppStore.largeImage`). `file`, the picture's file on this Mac, adds
    /// 「在预览中打开」 under it.
    func showsLarge(_ picture: LargeImageKey.Picture, label: String, file: String? = nil, load: @escaping @Sendable () async -> Data?) -> some View {
        modifier(ShowsLarge(picture: picture, label: label, file: file, load: load))
    }
}

private struct ShowsLarge: ViewModifier {
    let picture: LargeImageKey.Picture
    let label: String
    let file: String?
    let load: @Sendable () async -> Data?
    @Environment(\.shownLarge) private var shown
    @Local private var place = UUID()

    func body(content: Content) -> some View {
        let key = LargeImageKey(place: place, of: picture)
        let open: () -> Void = { shown?.wrappedValue = key }
        Button(action: open) { content }
            .buttonStyle(.plain).disabled(shown == nil)
            .accessibilityLabel(label).help(L.text("看大图，可以双指缩放或按 ⌘+ ⌘-"))
            .modifier(ClickProbe.Mark(label: label, id: place, action: open))
            .popover(isPresented: Binding(get: { shown?.wrappedValue == key },
                                          set: { if !$0, shown?.wrappedValue == key { shown?.wrappedValue = nil } })) {
                LargeImage(load: load, file: file)
            }
            .onDisappear { if shown?.wrappedValue == key { shown?.wrappedValue = nil } }
    }
}

/// A picture shown large in a popover, after a click on its thumbnail: the whole picture first,
/// then a pinch, a two-finger double-tap, a double-click, ⌘ with the wheel or ⌘+ ⌘- ⌘0 zoom it,
/// and two-finger scrolling or the wheel move about it.
struct LargeImage: View {
    /// Reads the picture's bytes, when the popover opens.
    let load: @Sendable () async -> Data?
    /// The picture's file on this Mac, if it is one.
    let file: String?
    @Local private var state: Read = .reading

    enum Read { case reading, unreadable, read(LargePicture) }

    var body: some View {
        Group {
            switch state {
            case .reading: ProgressView().controlSize(.small).frame(width: 160, height: 120)
            case .unreadable: Text(L.text("读不出这张图片")).foregroundStyle(.secondary).frame(width: 200, height: 120)
            case .read(let picture):
                let zoom = ImageZoom(picture)
                VStack(alignment: .trailing, spacing: 6) {
                    ZoomingImage(picture: picture, zoom: zoom).frame(width: zoom.frame.width, height: zoom.frame.height)
                    if let file, FileManager.default.fileExists(atPath: file) {
                        Button(L.text("在预览中打开")) { Self.preview(file) }.buttonStyle(.link).font(.caption)
                    }
                }
            }
        }
        .padding(8)
        .task {
            guard let data = await load() else { state = .unreadable; return }
            let picture = await Task.detached(priority: .userInitiated) { LargePicture.decode(data) }.value
            state = picture.map(Read.read) ?? .unreadable
        }
    }

    /// In Preview, to mark it up or keep a copy; where there is no Preview, in the app that opens pictures.
    private static func preview(_ file: String) {
        let url = URL(fileURLWithPath: file)
        guard let app = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Preview") else { NSWorkspace.shared.open(url); return }
        NSWorkspace.shared.open([url], withApplicationAt: app, configuration: NSWorkspace.OpenConfiguration())
    }
}

private struct ZoomingImage: NSViewRepresentable {
    let picture: LargePicture
    let zoom: ImageZoom
    func makeNSView(context: Context) -> ZoomScrollView { ZoomScrollView(image: picture.image, zoom: zoom) }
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

    init(image: CGImage, zoom: ImageZoom) {
        self.zoom = zoom
        super.init(frame: NSRect(origin: .zero, size: zoom.frame))
        contentView = CenteringClipView()
        documentView = PictureView(image: image, size: zoom.size)
        drawsBackground = false
        contentView.drawsBackground = false
        hasHorizontalScroller = true
        hasVerticalScroller = true
        autohidesScrollers = true
        scrollerStyle = .overlay
        allowsMagnification = true
        minMagnification = zoom.fit
        maxMagnification = zoom.most
        magnification = zoom.fit
        setAccessibilityLabel(L.text("大图"))
    }

    @available(*, unavailable) required init?(coder: NSCoder) { nil }

    /// Scroll bars over the picture, whatever the system asks for. Ones that take room of their own
    /// (a Mac with only a mouse, or 「显示滚动条」 set to 「始终」) come in along the bottom once
    /// zoomed in past the whole picture, in the middle of the zoom: the picture would ride up by
    /// their height, taking the spot under the pointer, or the one clicked, away from it.
    override var scrollerStyle: NSScroller.Style {
        get { super.scrollerStyle }
        set { super.scrollerStyle = .overlay }
    }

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

    /// Where the zoom under way is going; nil once it got there (or none was under way).
    var zooming: CGFloat? { going }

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

    /// ⌘ with the wheel or two fingers zooms about the pointer, as in Preview; without ⌘ they move
    /// about the picture.
    override func scrollWheel(with event: NSEvent) {
        guard event.modifierFlags.contains(.command) else { return super.scrollWheel(with: event) }
        let up = event.isDirectionInvertedFromDevice ? -event.scrollingDeltaY : event.scrollingDeltaY
        guard up != 0 else { return }
        // An event that came without a window has its place on the screen.
        let inWindow = event.window == nil ? (window?.convertPoint(fromScreen: event.locationInWindow) ?? .zero) : event.locationInWindow
        going = nil
        setMagnification(zoom.wheeled(magnification, up: up, precise: event.hasPreciseScrollingDeltas), centeredAt: contentView.convert(inWindow, from: nil))
    }

    /// The trackpad's two-finger double-tap: the same as a double-click there.
    override func smartMagnify(with event: NSEvent) { toggle(at: event.locationInWindow) }

    /// Between the whole picture and zoomed in on the point clicked (in window coordinates). From
    /// where the zoom under way is going, as the keys step: a double-click while ⌘+ was still on its
    /// way from the whole picture zoomed in further instead of back out.
    func toggle(at point: NSPoint) {
        zoom(to: zoom.toggled(going ?? magnification), at: contentView.convert(point, from: nil))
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

/// The picture at its size in points, as its layer's contents: zooming scales the layer on the
/// graphics card, and nothing is drawn again or decoded again at each magnification. A
/// double-click on it zooms in there or back out.
private final class PictureView: NSView {
    let image: CGImage

    init(image: CGImage, size: CGSize) {
        self.image = image
        super.init(frame: NSRect(origin: .zero, size: size))
        wantsLayer = true
        layerContentsRedrawPolicy = .onSetNeedsDisplay
        setAccessibilityElement(true)
        setAccessibilityRole(.image)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { nil }

    override var wantsUpdateLayer: Bool { true }

    override func updateLayer() {
        layer?.contents = image
        layer?.contentsGravity = .resize
    }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 2, let scroll = enclosingScrollView as? ZoomScrollView { scroll.toggle(at: event.locationInWindow) }
        else { super.mouseDown(with: event) }
    }
}
