import AppKit
import JanusBase
@testable import JanusDesign
@testable import JanusSession
import JanusState
import SwiftUI
import Testing

/// Sections enough for many windows, each a heading and code.
private let long = (0..<60).map { "## 第 \($0) 节\n\n说明第 \($0) 节。\n\n```python\nprint(\($0))\nprint(\($0))\nprint(\($0))\n```" }.joined(separator: "\n\n")

/// What is out of sight of a document is not made: each block of it cost every step of a scroll.
@Test @MainActor func aDocumentMakesOnlyWhatIsInSight() {
    let window = unshown(MarkdownDocumentView(store: testStore, text: long, file: nil), NSSize(width: 700, height: 500))
    let made = window.contentView.map { find(CodeTextView.self, in: $0).count } ?? 0
    #expect(made > 0 && made < 20, "\(made) of 60")
}

extension RealWindow {
    /// A link to a heading gets there, also where nothing of it was made yet. The way there is animated, which only a window on screen is.
    @Test @MainActor func aLinkReachesAHeadingOutOfSight() async throws {
        @MainActor final class Jump { var go: (String) -> Void = { _ in } }
        let jump = Jump(), nodes = MDDoc.parse(long)
        let window = await shown(ScrollViewReader { proxy in
            ScrollView { MDPage(nodes: nodes, base: nil) }
                .onAppear { jump.go = { id in if let place = MDDoc.place(of: id, in: nodes) { withAnimation { proxy.scrollTo(place, anchor: .top) } } } }
        })
        defer { window.close() }
        let list = try #require(window.contentView.flatMap { find(NSScrollView.self, in: $0).first })
        for n in [40, 3, 55] {
            jump.go("第-\(n)-节")
            /// How far below the top the code of that section is, which is a little under its heading.
            func down() -> CGFloat? {
                find(CodeTextView.self, in: list).first { $0.string.hasPrefix("print(\(n))") }.map { $0.convert($0.bounds, to: list.contentView).minY - list.contentView.bounds.minY }
            }
            let end = ContinuousClock.now + .seconds(3)
            while down().map({ $0 > 0 && $0 < 150 }) != true, .now < end { try? await Task.sleep(for: .milliseconds(50)) }
            // And stays.
            try? await Task.sleep(for: .milliseconds(500))
            let at = try #require(down(), "section \(n) was not made")
            #expect(at > 0 && at < 150, "section \(n) is \(at) down")
        }
    }
}
