import AppKit
import JanusDesign
import SwiftUI

/// Where the conversation with the steward is scrolled to. The scroll view alone holds that: it is moved from
/// where it is at that moment, in the very layout that made the conversation taller. SwiftUI's own ways
/// (`ScrollPosition`, `scrollTo`, an anchor for a new size) fix the place to go to and scroll there on a later
/// turn of the main queue: a step swiped in between was taken back.
@MainActor
final class ThreadScroll {
    enum Heading: Equatable {
        case end, draft(String)
    }

    /// Where each draft's card is among what is built.
    var drafts: [String: CGRect] = [:]

    private weak var scroll: NSScrollView?
    private weak var finder: ThreadScrollFinder.Finder?
    /// Where it was when last looked at: how tall what is built is, and how far down the view's top.
    private var height: CGFloat = 0, top: CGFloat = 0
    /// The end is in view, and stays there as what is said gets longer. Further up, what is read stays.
    private var atEnd = true
    /// Messages were put in above and are not laid out yet.
    private var adding = false
    /// A look at whether more or fewer are to be built is due.
    private var looking = false
    /// Where the view is being taken, until it is there or the person scrolls.
    private var heading: Heading?
    /// How many times it was sent somewhere: only the last one arrives.
    private var sent = 0
    /// The person's fingers, or what they set going, move the view.
    private var swiped = false

    /// Takes the view there, also as that place moves meanwhile.
    func go(to place: Heading) {
        // At the end it stays there by itself.
        if place == .end, atEnd, heading == nil { return }
        heading = place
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

    /// What is built, or the view, has another size.
    @objc private func resized() {
        guard let scroll, let document = scroll.documentView else { return }
        let more = document.frame.height - height
        height = document.frame.height
        let above = adding ? more : 0
        if more != 0 { adding = false }
        if heading == nil {
            put(atEnd ? end : scroll.contentView.bounds.minY + above)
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

    private var end: CGFloat { max(0, height - (scroll?.contentView.bounds.height ?? 0)) }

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
        if case .draft(let id) = heading, let card = drafts[id] { to = min(end, max(0, card.midY - clip.bounds.height / 2)) }
        sent += 1
        let this = sent
        guard abs(clip.bounds.minY - to) >= 1, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return arrive(to) }
        NSAnimationContext.runAnimationGroup { context in
            context.duration = Motion.seconds
            context.timingFunction = CAMediaTimingFunction(name: .easeOut)
            clip.animator().setBoundsOrigin(NSPoint(x: clip.bounds.minX, y: to))
        } completionHandler: { [weak self] in
            MainActor.assumeIsolated {
                guard let self, self.sent == this, self.heading != nil else { return }
                self.arrive(to)
            }
        }
    }

    private func arrive(_ y: CGFloat) {
        heading = nil
        put(y)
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
            guard let scroll, let finder, heading == nil, !adding else { return }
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

/// Inside the conversation's scroll view, to find it by, and what it has built.
struct ThreadScrollFinder: NSViewRepresentable {
    let thread: ThreadScroll
    /// Builds the messages before those built; nil when all are.
    let older: (() -> Void)?
    /// Lets go of those far above the end; nil when there are few.
    let fewer: (() -> Void)?

    func makeNSView(context: Context) -> Finder { Finder() }

    func updateNSView(_ view: Finder, context: Context) {
        (view.thread, view.older, view.fewer) = (thread, older, fewer)
        thread.found(by: view)
        thread.look()
    }

    /// Holds what builds them, not `ThreadScroll`, which that holds in turn.
    final class Finder: NSView {
        fileprivate var thread: ThreadScroll?
        fileprivate var older: (() -> Void)?, fewer: (() -> Void)?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            thread?.found(by: self)
        }
    }
}
