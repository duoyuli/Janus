import AppKit
import SwiftUI
import Testing
@testable import Janus

/// A consolidation page as it is built: its heading, what the consolidation came to (a `Note` whose
/// text sizes to its content) and the conversation, which takes the rest.
@MainActor private func consolidationLike(_ summary: String) -> some View {
    VStack(alignment: .leading, spacing: 14) {
        Text(verbatim: "整理团队记忆").font(.title3)
        Note(text: summary, tone: .green)
        ScrollView { Text(verbatim: summary) }
            .frame(maxHeight: .infinity)
    }
    .padding(20)
}

/// The summary a consolidation that changed nothing wrote, with a run of characters that cannot
/// break, a path and JSON in it.
private let longSummary = "整理完了：改了 0 条，删了 0 条。这次没有改动：团队记忆仍为空（0 条）。没有可合并、改正或删除的记忆；"
    + String(repeating: "x", count: 160) + " /Users/someone/projects/a/very/long/path/that/goes/on/and/on/and/on.swift "
    + #"{"memories": [], "consolidation": {"running": null, "last": null, "deliveredSince": 0, "canStart": false}}"#

/// The window asks the page in its detail column for its smallest size at zero width: the page
/// answers zero, so text that sizes to its content (one character a line at that width) does not
/// become the window's minimum height. It did, and the page and the sidebar were laid out taller
/// than the window and centred: the page's title, its composer and the sidebar's rows went out
/// of view (a consolidation's summary did it).
@Test @MainActor func aPageDoesNotSetTheWindowsMinimumSize() {
    let page = NSHostingController(rootView: consolidationLike(longSummary).detailPage())
    let least = page.sizeThatFits(in: .zero)
    #expect(least.height == 0 && least.width == 0, "the page in the detail column answers zero (\(least))")
    // The trap it guards against: the same page filling the column without it asks for a height
    // far past any window (if this stops holding, the test above no longer shows anything).
    let bare = NSHostingController(rootView: consolidationLike(longSummary).frame(maxWidth: .infinity, maxHeight: .infinity))
    #expect(bare.sizeThatFits(in: .zero).height > 2000, "text that sizes to its content is one character a line at zero width")
}

/// In the window's own column the page still fills it, at any width, and its long lines wrap
/// within it: nothing in it is wider than the column.
@Test @MainActor func aPageFillsItsColumnAndWrapsWithinIt() {
    let page = NSHostingController(rootView: consolidationLike(longSummary).detailPage())
    for size in [CGSize(width: 760, height: 600), CGSize(width: 1180, height: 900)] {
        #expect(page.sizeThatFits(in: size) == size, "the page takes the column it is given (\(size))")
    }
    let note = NSHostingController(rootView: Note(text: longSummary, tone: .green))
    let fitted = note.sizeThatFits(in: CGSize(width: 500, height: 100_000))
    #expect(fitted.width <= 500.5 && fitted.height < 400, "the note wraps within its width (\(fitted))")
}
