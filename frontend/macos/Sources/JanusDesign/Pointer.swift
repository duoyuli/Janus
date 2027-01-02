import AppKit
import SwiftUI

extension View {
    /// Hears the pointer come over this view and leave it, in place of SwiftUI's own `onHover`. One `onHover`
    /// anywhere in a window has SwiftUI ask every view of it again what lies under the pointer whenever anything
    /// is laid out, which each step of a scroll is: a page with one took three times as long over a step as the
    /// same page with none. Here the window tracks the pointer once (`hearsPointer()`) and asks each view
    /// where it is as the pointer moves, and as anything changes under it: with a tracked `NSView` of its own each, they were a quarter of what opening a page
    /// of the settings took, and a view that says where it is as it moves costs every step of a scroll.
    package func onPointer(perform told: @escaping (Bool) -> Void) -> some View { modifier(Hearing(told: told)) }

    /// Keeps the pointer from what this view lies over, where that takes up the same place in the window.
    package func overOthers() -> some View { modifier(Covering()) }

    /// Tracks the pointer for every `onPointer` in a window, sheet or popover; given to each by `janusLook()`.
    func hearsPointer() -> some View { modifier(PointerRoot()) }
}

/// Where a view that hears the pointer is, and what it was told last.
@MainActor private final class PointerSpot {
    var told: (Bool) -> Void = { _ in }
    /// Asked where the view is, whenever that matters.
    var place: GeometryProxy?
    /// What it lies in, of all that lies over others.
    var covers = PointerCovers()
    private(set) var inside = false

    /// Whether `point` of the window is on what of it is in sight.
    func contains(_ point: CGPoint) -> Bool {
        guard let place else { return false }
        let frame = place.frame(in: .global)
        guard frame.contains(point) else { return false }
        let at = CGPoint(x: point.x - frame.minX, y: point.y - frame.minY)
        return [Axis.vertical, .horizontal].allSatisfy { place.bounds(of: .scrollView(axis: $0))?.contains(at) ?? true }
    }

    func tell(_ now: Bool) {
        guard now != inside else { return }
        inside = now
        told(now)
    }
}

private struct Hearing: ViewModifier {
    let told: (Bool) -> Void
    @Local private var spot = PointerSpot()
    @Environment(\.pointerField) private var field
    @Environment(\.pointerCovers) private var covers

    func body(content: Content) -> some View {
        let _ = (spot.told, spot.covers) = (told, covers)
        content
            .onGeometryChange(for: Place.self) { Place(asked: $0, size: $0.size) } action: { [spot] in spot.place = $0.asked }
            // A lazy list keeps the rows that scrolled away.
            .onAppear { [spot, field] in field?.add(spot) }
            .onDisappear { [spot, field] in field?.remove(spot) }
    }

    /// Another only as the size is: where it is changes at every step of a scroll.
    private struct Place: Equatable {
        let asked: GeometryProxy, size: CGSize
        static func == (a: Place, b: Place) -> Bool { a.size == b.size }
    }
}

/// The views of one window that hear the pointer.
@MainActor private final class PointerField {
    private var spots: [ObjectIdentifier: PointerSpot] = [:]
    private let covers = NSHashTable<PointerCoverView>.weakObjects()
    /// Where the pointer was last, in the window as AppKit and as SwiftUI counts; nil once it left.
    private var pointer: (window: NSPoint, global: CGPoint)?
    private var watch: CFRunLoopObserver?

    func add(_ spot: PointerSpot) { spots[ObjectIdentifier(spot)] = spot }

    func remove(_ spot: PointerSpot) {
        spots[ObjectIdentifier(spot)] = nil
        spot.tell(false)
    }

    func add(_ cover: PointerCoverView) { covers.add(cover) }

    func pointer(at place: (window: NSPoint, global: CGPoint)?) {
        pointer = place
        look()
        if place == nil { stopWatching() } else if watch == nil { startWatching() }
    }

    /// What is under a pointer at rest changes as rows go or move up, and as what lies over them comes or leaves, and nothing
    /// tells of all of that: with the pointer in the window it is looked at again whenever the app has done something, once
    /// that is laid out (Core Animation's commit, at 2,000,000, is before this). Each frame of an animation and each step of a
    /// scroll is such a time; an app at rest has none.
    private func startWatching() {
        let times = CFRunLoopActivity.beforeWaiting.rawValue | CFRunLoopActivity.exit.rawValue
        watch = CFRunLoopObserverCreateWithHandler(nil, times, true, 2_000_001) { [weak self] observer, _ in
            MainActor.assumeIsolated {
                guard let self else { return CFRunLoopObserverInvalidate(observer) }
                // What those who heard it change is drawn in another pass.
                if self.look() { CFRunLoopWakeUp(CFRunLoopGetMain()) }
            }
        }
        CFRunLoopAddObserver(CFRunLoopGetMain(), watch, .commonModes)
    }

    private func stopWatching() {
        watch.map(CFRunLoopObserverInvalidate)
        watch = nil
    }

    /// Tells who the pointer came to and who it left; whether there was anyone.
    @discardableResult
    private func look() -> Bool {
        let at = pointer, top = at.flatMap { cover(at: $0.window) }
        func hears(_ spot: PointerSpot) -> Bool {
            guard let at, top.map(spot.covers.has) ?? true else { return false }
            return spot.contains(at.global)
        }
        let changed = spots.values.filter { hears($0) != $0.inside }
        // Who it left hears first.
        let (left, came) = (changed.filter(\.inside), changed.filter { !$0.inside })
        left.forEach { $0.tell(false) }
        came.forEach { $0.tell(true) }
        return !changed.isEmpty
    }

    /// The frontmost of what lies over others there.
    private func cover(at place: NSPoint) -> PointerCover? {
        covers.allObjects.filter { $0.window != nil && $0.convert($0.bounds, to: nil).contains(place) }
            .max { $1.isInFront(of: $0) }?.cover
    }
}

private struct PointerRoot: ViewModifier {
    @Local private var field = PointerField()

    func body(content: Content) -> some View {
        content
            .environment(\.pointerField, field)
            .environment(\.pointerCovers, PointerCovers())
            .background(GeometryReader { geo in PointerTrack(field: field, origin: geo.frame(in: .global).origin) }.accessibilityHidden(true))
    }
}

private struct PointerTrack: NSViewRepresentable {
    let field: PointerField
    let origin: CGPoint

    func makeNSView(context: Context) -> TrackView { TrackView(frame: .zero) }
    func updateNSView(_ view: TrackView, context: Context) { (view.field, view.origin) = (field, origin) }

    final class TrackView: PointerView {
        var field: PointerField?
        var origin = CGPoint.zero

        override var isFlipped: Bool { true }
        override func hitTest(_ point: NSPoint) -> NSView? { nil }
        // The whole window lies over this view: the field knows what lies over each of the others.
        override func mouseEntered(with event: NSEvent) { mouseMoved(with: event) }
        override func mouseMoved(with event: NSEvent) {
            let at = convert(event.locationInWindow, from: nil)
            field?.pointer(at: (event.locationInWindow, CGPoint(x: at.x + origin.x, y: at.y + origin.y)))
        }
        override func mouseExited(with event: NSEvent) { field?.pointer(at: nil) }
    }
}

/// One view that lies over others (`overOthers()`).
@MainActor private final class PointerCover {}

/// What a view lies in, of all that lies over others.
private struct PointerCovers: Equatable {
    private var all: [PointerCover] = []
    func has(_ cover: PointerCover) -> Bool { all.contains { $0 === cover } }
    func with(_ cover: PointerCover) -> PointerCovers {
        var more = self
        more.all.append(cover)
        return more
    }
    static func == (a: PointerCovers, b: PointerCovers) -> Bool { a.all.elementsEqual(b.all, by: ===) }
}

private struct Covering: ViewModifier {
    @Local private var cover = PointerCover()
    @Environment(\.pointerCovers) private var covers

    func body(content: Content) -> some View {
        content.environment(\.pointerCovers, covers.with(cover)).background(CoverPlace(cover: cover).accessibilityHidden(true))
    }
}

private struct CoverPlace: NSViewRepresentable {
    let cover: PointerCover
    @Environment(\.pointerField) private var field

    func makeNSView(context: Context) -> PointerCoverView { PointerCoverView() }
    func updateNSView(_ view: PointerCoverView, context: Context) {
        view.cover = cover
        field?.add(view)
    }
}

/// What `overOthers()` puts behind a view: it only says where that is.
private final class PointerCoverView: NSView {
    var cover: PointerCover?
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    /// Whether this one is drawn after `other`, in the same window.
    func isInFront(of other: NSView) -> Bool {
        func path(_ view: NSView) -> [NSView] { Array(sequence(first: view, next: \.superview)).reversed() }
        for (mine, its) in zip(path(self), path(other)) where mine !== its {
            guard let all = mine.superview?.subviews, let a = all.firstIndex(of: mine), let b = all.firstIndex(of: its) else { return false }
            return a > b
        }
        return false
    }
}

private struct PointerFieldKey: EnvironmentKey { static let defaultValue: PointerField? = nil }
private struct PointerCoversKey: EnvironmentKey { static let defaultValue = PointerCovers() }
extension EnvironmentValues {
    fileprivate var pointerField: PointerField? {
        get { self[PointerFieldKey.self] }
        set { self[PointerFieldKey.self] = newValue }
    }
    fileprivate var pointerCovers: PointerCovers {
        get { self[PointerCoversKey.self] }
        set { self[PointerCoversKey.self] = newValue }
    }
}

/// A view that is told where on it the pointer is.
open class PointerView: NSView {
    /// What lies over this view, looked for as the pointer comes in.
    private var covers: [PointerCoverView] = []

    public override init(frame: NSRect) {
        super.init(frame: frame)
        // What is seen of a view that does not clip reaches past it, as far as what it scrolls in: it hears the pointer
        // there, and draws that much again at every step.
        clipsToBounds = true
    }

    public required init?(coder: NSCoder) { nil }

    /// The pointer is at `place` now, or left: also for what lies over this view (`overOthers()`).
    open func pointer(at place: NSPoint?) {}

    open override func updateTrackingAreas() {
        super.updateTrackingAreas()
        // A tooltip has an area of its own.
        if !trackingAreas.contains(where: { $0.owner === self && $0.options.contains(.mouseMoved) }) {
            addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: self))
        }
    }

    open override func mouseEntered(with event: NSEvent) {
        covers = window?.contentView.map { Self.covers(in: $0, over: self) } ?? []
        look(event.locationInWindow)
    }

    open override func mouseMoved(with event: NSEvent) { look(event.locationInWindow) }
    open override func mouseExited(with event: NSEvent) { pointer(at: nil) }

    private func look(_ at: NSPoint) {
        pointer(at: covers.contains { $0.window === window && $0.convert($0.bounds, to: nil).contains(at) } ? nil : convert(at, from: nil))
    }

    /// The covers in front of `view`: those that come after it where the window is drawn in order.
    private static func covers(in content: NSView, over view: NSView) -> [PointerCoverView] {
        var found: [PointerCoverView] = []
        func gather(_ v: NSView) {
            if let cover = v as? PointerCoverView { found.append(cover) } else { v.subviews.forEach(gather) }
        }
        var at = view
        while at !== content, let parent = at.superview {
            if let i = parent.subviews.firstIndex(of: at) { parent.subviews[(i + 1)...].forEach(gather) }
            at = parent
        }
        return found
    }
}
