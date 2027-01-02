import AppKit
@testable import JanusDesign
import SwiftUI
import Testing

/// What a list of lines of one height shows, by what each is called.
@MainActor @Observable private final class Lines {
    var all: [String]
    let thread = ThreadScroll()
    init(_ n: Int) { all = (0..<n).map { "line \($0)" } }

    static let tall: CGFloat = 50
    func above(_ n: Int) { all = (0..<n).map { "older \($0)" } + all }
}

private struct LinesView: View {
    let lines: Lines

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                ForEach(lines.all, id: \.self) { name in
                    Text(verbatim: name).frame(maxWidth: .infinity).frame(height: Lines.tall).marked(name, in: lines.thread, "lines", on: name == "line 20")
                }
            }
            .coordinateSpace(.named("lines"))
            .background(ThreadScrollFinder(thread: lines.thread, first: lines.all.first))
        }
    }
}

/// `lines` in a window that never comes on the screen: what is laid out does without.
@MainActor private final class LinesPage {
    let content: NSHostingView<LinesView>
    private let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [.titled], backing: .buffered, defer: false)

    init(_ lines: Lines) {
        content = NSHostingView(rootView: LinesView(lines: lines))
        window.isReleasedWhenClosed = false
        window.contentView = content
    }

    func settle() async { for _ in 0..<10 { content.layoutSubtreeIfNeeded(); try? await Task.sleep(for: .milliseconds(20)) } }
}

/// Taken to a line at once, with no way shown there, at the very moment lines are put in above it: it stands in the middle.
@Test(arguments: ["before", "with it", "a turn after", "laid out first"])
@MainActor func aLineIsGoneToAsOthersComeAboveIt(when: String) async throws {
    let lines = Lines(60), page = LinesPage(lines)
    await page.settle()
    let scroll = try #require(find(NSScrollView.self, in: page.content).first)
    #expect(lines.thread.atEnd)
    let go = { lines.thread.go(to: .mark("line 20", middle: true), animated: false) }
    switch when {
    case "before": lines.above(10); go()
    case "with it": go(); lines.above(10)
    case "a turn after": go(); DispatchQueue.main.async { lines.above(10) }
    default: lines.above(10); go(); page.content.layoutSubtreeIfNeeded()
    }
    await page.settle()
    #expect(scroll.documentView?.frame.height == 70 * Lines.tall)
    #expect(abs(scroll.contentView.bounds.midY - 30.5 * Lines.tall) < 1, "\(scroll.contentView.bounds.midY)")
}

/// Sent elsewhere just as it got to where it was sent before, it goes there.
@Test @MainActor func aPlaceGoneToRightAfterAnotherIsGoneTo() async {
    let lines = Lines(60), page = LinesPage(lines)
    await page.settle()
    lines.thread.go(to: .mark("line 20", middle: true), animated: false)
    DispatchQueue.main.async { lines.thread.go(to: .end, animated: false) }
    await page.settle()
    #expect(lines.thread.atEnd)
}
