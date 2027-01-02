import AppKit
import SwiftUI

/// Where a conversation is scrolled to. The scroll view alone holds that: it is moved from where it is at that
/// moment, in the very layout that made the conversation taller. SwiftUI's own ways (`ScrollPosition`, `scrollTo`, an
/// anchor for a new size) fix the place to go to and scroll there on a later turn of the main queue: a step swiped in
/// between was taken back. Its anchor at the end also lets go once the view is a point above it, and rows put in above
/// then moved what is read by their height.
@MainActor @Observable
package final class ThreadScroll {
    package enum Heading: Equatable {
        case end
        /// To what `marks` has under the name, at the top of the view or in its middle.
        case mark(String, middle: Bool)
    }

    /// The end is in view, or all but: what the person is shown as being at the newest. Told a turn later, as it may
    /// change in the middle of a layout.
    package private(set) var near = true

    /// Where what can be gone to is among what is built (`marked`).
    @ObservationIgnored fileprivate var marks: [String: CGRect] = [:] {
        didSet { if case .mark(let name, _)? = heading, marks[name] != oldValue[name] { head() } }
    }

    @ObservationIgnored private weak var scroll: NSScrollView?
    @ObservationIgnored private weak var finder: ThreadScrollFinder.Finder?
    /// Where it was when last looked at: how tall what is built is, and how far down the view's top.
    @ObservationIgnored private var height: CGFloat = 0
    @ObservationIgnored private var top: CGFloat = 0
    /// The very end is in view, and stays there as what is said gets longer. Further up, what is read stays.
    @ObservationIgnored package private(set) var atEnd = true
    /// The first of what is built is another one, and that is not laid out yet.
    @ObservationIgnored private var adding = false
    /// How much taller what is above the view is about to be (`grows`).
    @ObservationIgnored private var growing: CGFloat = 0
    /// A look at whether more or fewer are to be built is due.
    @ObservationIgnored private var looking = false
    /// Where the view is being taken, until it is there or the person scrolls.
    @ObservationIgnored private var heading: Heading?
    @ObservationIgnored private var animated = true
    /// How many times it was sent somewhere: only the last one arrives.
    @ObservationIgnored private var sent = 0
    /// The person's fingers, or what they set going, move the view.
    @ObservationIgnored private var swiped = false

    /// How close to the end still counts as being there.
    package static let slack: CGFloat = 32

    package init() {}

    /// Takes the view there, also as that place moves meanwhile.
    package func go(to place: Heading, animated: Bool = true) {
        // At the end it stays there by itself.
        if place == .end, atEnd, heading == nil { return }
        (heading, self.animated) = (place, animated)
        sent += 1
        // Once what it goes to is laid out.
        DispatchQueue.main.async { [self] in head() }
    }

    fileprivate func found(by finder: ThreadScrollFinder.Finder) {
        self.finder = finder
        guard let view = finder.enclosingScrollView, let document = view.documentView, view !== scroll else { return }
        NotificationCenter.default.removeObserver(self)
        scroll = view
        (height, top, atEnd) = (0, 0, true)
        view.contentView.postsBoundsChangedNotifications = true
        view.contentView.postsFrameChangedNotifications = true
        document.postsFrameChangedNotifications = true
        for (name, of, what) in [(NSView.frameDidChangeNotification, document, #selector(resized)), (NSView.frameDidChangeNotification, view.contentView, #selector(resized)),
                                 (NSView.boundsDidChangeNotification, view.contentView, #selector(moved)),
                                 (NSScrollView.willStartLiveScrollNotification, view, #selector(began)), (NSScrollView.didEndLiveScrollNotification, view, #selector(ended))] {
            NotificationCenter.default.addObserver(self, selector: what, name: name, object: of)
        }
        resized()
    }

    /// Others are put in above what was built, or taken out there: the next change of the height is theirs.
    fileprivate func firstChanged() { adding = true }

    /// `part`, a piece of what is built, is about to be `height` tall: a picture takes the place of its words. Where it is
    /// above what is seen, what is read stays where it is.
    package func grows(_ part: NSView, to height: CGFloat) {
        guard !atEnd, let scroll, let document = scroll.documentView, part.isDescendant(of: document) else { return }
        // A part that is seen grows downwards, as it is looked at.
        guard part.convert(part.bounds, to: document).maxY <= scroll.contentView.bounds.minY - start else { return }
        growing += height - part.bounds.height
    }

    /// What is built, or the view, has another size.
    @objc private func resized() {
        guard let scroll, let document = scroll.documentView else { return }
        let more = document.frame.height - height
        height = document.frame.height
        let above = adding ? more : growing
        if more != 0 { (adding, growing) = (false, 0) }
        if heading == nil {
            put(atEnd ? end : scroll.contentView.bounds.minY + (more == 0 ? 0 : above))
        } else if more != 0 {
            head()
        }
        look()
    }

    @objc private func moved() {
        guard let scroll, let document = scroll.documentView else { return }
        // What is built got taller in the same moment: that comes first.
        if document.frame.height != height { return resized() }
        let now = scroll.contentView.bounds.minY
        guard now != top else { return }
        top = now
        atEnd = end - now < 1
        look()
    }

    @objc private func began() {
        swiped = true
        guard heading != nil, let clip = scroll?.contentView else { return }
        heading = nil
        // From here on it goes where the person takes it: the way there ends at once.
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0
            clip.animator().setBoundsOrigin(clip.bounds.origin)
        }
    }

    @objc private func ended() {
        swiped = false
        look()
    }

    /// The view's top when the first line, or the last, is in view with the margin around them.
    private var start: CGFloat { -(scroll?.contentInsets.top ?? 0) }
    private var end: CGFloat { max(start, height + (scroll?.contentInsets.bottom ?? 0) - (scroll?.contentView.bounds.height ?? 0)) }

    private func put(_ y: CGFloat) {
        guard let scroll else { return }
        let clip = scroll.contentView
        if clip.bounds.minY != y { clip.scroll(to: NSPoint(x: clip.bounds.minX, y: y)) }
        scroll.reflectScrolledClipView(clip)
        top = clip.bounds.minY
        atEnd = end - top < 1
    }

    private func head() {
        guard let heading, let scroll else { return }
        let clip = scroll.contentView
        var to = end
        if case .mark(let name, let middle) = heading {
            // It goes there once that is laid out (`marks`).
            guard let mark = marks[name] else { return }
            to = min(end, max(start, middle ? mark.midY - clip.bounds.height / 2 : mark.minY + start))
        }
        sent += 1
        let this = sent
        guard animated, abs(clip.bounds.minY - to) >= 1, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else {
            put(to)
            // Let go of a turn later: of what is put in above at this moment, `marks` tells only after the height did.
            return DispatchQueue.main.async { [self] in if sent == this { arrive() } }
        }
        NSAnimationContext.runAnimationGroup { context in
            context.duration = Motion.seconds
            context.timingFunction = CAMediaTimingFunction(name: .easeOut)
            clip.animator().setBoundsOrigin(NSPoint(x: clip.bounds.minX, y: to))
        } completionHandler: { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.sent == this, self.heading != nil else { return }
                self.put(to)
                self.arrive()
            }
        }
    }

    private func arrive() {
        heading = nil
        look()
    }

    /// Whatever brings the top of what is built within a view's height of what is seen (opening, the person
    /// scrolling up, VoiceOver going there) builds the messages before it, a batch at a time, once what is there
    /// is drawn. Back at the end after reading far up, with nothing moving, those up there are let go.
    fileprivate func look() {
        guard !looking else { return }
        looking = true
        DispatchQueue.main.async { [self] in
            looking = false
            guard let scroll, let finder else { return }
            let close = heading == .end || end - top <= Self.slack
            if near != close { near = close }
            guard heading == nil, !adding else { return }
            let view = scroll.contentView.bounds.height
            if atEnd, !swiped, let fewer = finder.fewer {
                fewer()
            } else if view > 0, top < view, let older = finder.older {
                adding = true
                older()
            }
        }
    }
}

private struct ThreadScrollKey: EnvironmentKey {
    static let defaultValue: ThreadScroll? = nil
}

extension EnvironmentValues {
    /// The conversation a view is in, for one that grows by itself (`ThreadScroll.grows`).
    package var threadScroll: ThreadScroll? {
        get { self[ThreadScrollKey.self] }
        set { self[ThreadScrollKey.self] = newValue }
    }
}

extension View {
    /// What `thread` can go to under `name` while `on`: where it is in `space`, which all that is built is laid out in.
    /// Once it is let go of, so is where it was: built again, it may be elsewhere.
    package func marked(_ name: String, in thread: ThreadScroll, _ space: String, on: Bool = true) -> some View {
        onGeometryChange(for: CGRect?.self) { on ? $0.frame(in: .named(space)) : nil } action: { thread.marks[name] = $0 }
            .onDisappear { thread.marks[name] = nil }
    }
}

/// Inside the conversation's scroll view, behind all that is built, to find it by.
package struct ThreadScrollFinder: NSViewRepresentable {
    let thread: ThreadScroll
    /// The first of what is built, by its id.
    let first: AnyHashable?
    /// Builds those before it, as the person comes near them; nil when all are, or when they ask for them.
    let older: (() -> Void)?
    /// Lets go of those far above the end; nil when there are few.
    let fewer: (() -> Void)?

    package init(thread: ThreadScroll, first: AnyHashable?, older: (() -> Void)? = nil, fewer: (() -> Void)? = nil) {
        (self.thread, self.first, self.older, self.fewer) = (thread, first, older, fewer)
    }

    package func makeNSView(context: Context) -> Finder { Finder() }

    package func updateNSView(_ view: Finder, context: Context) {
        if view.thread != nil, view.first != first { thread.firstChanged() }
        (view.thread, view.first, view.older, view.fewer) = (thread, first, older, fewer)
        thread.found(by: view)
        thread.look()
    }

    /// Holds what builds them, not `ThreadScroll`, which that holds in turn.
    package final class Finder: NSView {
        fileprivate var thread: ThreadScroll?
        fileprivate var first: AnyHashable?
        fileprivate var older: (() -> Void)?, fewer: (() -> Void)?

        override package func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            thread?.found(by: self)
        }
    }
}
