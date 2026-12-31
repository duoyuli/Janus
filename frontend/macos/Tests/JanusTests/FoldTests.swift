import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusSession
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

extension RealWindow {
    /// How large the part is, in points, in which `a` and `b` differ; none where they are the same.
    private static func differ(_ a: NSBitmapImageRep, _ b: NSBitmapImageRep) throws -> CGSize {
        let (p, q) = (try #require(a.bitmapData), try #require(b.bitmapData)), row = a.bytesPerRow, bytes = a.bitsPerPixel / 8
        let rows = (0..<a.pixelsHigh).filter { memcmp(p + $0 * row, q + $0 * row, row) != 0 }
        guard let top = rows.first, let bottom = rows.last else { return .zero }
        // From either side in to the first that differs.
        let ends = rows.map { y in
            let (one, other) = (p + y * row, q + y * row)
            var (left, right) = (0, row - 1)
            while one[left] == other[left] { left += 1 }
            while one[right] == other[right] { right -= 1 }
            return (left / bytes, right / bytes)
        }
        let scale = CGFloat(a.pixelsWide) / a.size.width
        return CGSize(width: CGFloat(ends.map(\.1).max()! - ends.map(\.0).min()! + 1) / scale, height: CGFloat(bottom - top + 1) / scale)
    }

    /// Pictures of `shown` right after `act`, as long as anything of the app moves: each is as it was or as it comes to be, but for the
    /// arrow that turns. A row that fades where the next one already slides in is neither.
    @MainActor private static func turnsAtOnce(_ shown: Clicked, _ what: String, _ act: () throws -> Void) async throws {
        await shown.settle()
        let before = try shown.picture()
        try act()
        var during: [NSBitmapImageRep] = []
        let until = ContinuousClock.now + .milliseconds(260)
        while ContinuousClock.now < until {
            during.append(try shown.picture())
            try await Task.sleep(for: .milliseconds(8))
        }
        await shown.settle()
        let after = try shown.picture()
        #expect(try differ(before, after).height > 40, "\(what): it folds")
        #expect(during.count > 5)
        for (i, picture) in during.enumerated() {
            let (was, comes) = (try differ(picture, before), try differ(picture, after))
            #expect([was, comes].contains { $0.width <= 20 && $0.height <= 20 }, "\(what), picture \(i) of \(during.count): \(was) from what it was, \(comes) from what it comes to")
        }
    }

    /// What the sidebar folds, opens and puts in another order is there at once: no word is ever drawn over another.
    @Test @MainActor func theSidebarNeverDrawsARowOverAnother() async throws {
        func row(_ id: String, _ title: String, under: [JSON] = [], more: Int = 0) -> JSON {
            ["id": JSON(id), "owner": "solo", "title": JSON(title), "time": "昨天", "people": [["id": "a", "name": "甲"]],
             "under": under.isEmpty ? .null : ["label": "", "records": .array(under), "more": JSON(more)]]
        }
        let work = (0..<14).map { row("w\($0)", "派出去的第 \($0) 件") }
        func side(_ order: [Int]) -> JSON {
            let records = [row("hub", "把合计改对", under: Array(work[..<4]), more: 10), row("b", "给项目取个名字"), row("c", "整理依赖")]
            return ["projects": [["id": "p", "name": "账本", "records": .array(order.map { records[$0] })], ["id": "q", "name": "官网", "records": [row("d", "改首页")]]],
                    "leftovers": ["records": [row("e", "以前的事"), row("f", "更早的事")]]]
        }
        let stores = AppStores.forTests(API(replay: WorkServer(work))), model = stores.sidebar
        stores.root.sidebar = SidebarView(side([0, 1, 2]))
        for id in model.folded { model.fold(id) }
        for id in model.unfolded { model.unfold(id) }
        (model.grouping, model.leftoversOpen) = (.project, false)
        let shown = Clicked(HStack(spacing: 0) { Sidebar(stores: stores); Color.clear }, width: 400, height: 900)
        defer { shown.window.close() }
        try await Self.turnsAtOnce(shown, "work opened") { model.unfold("hub") }
        try await Self.turnsAtOnce(shown, "work folded") { model.unfold("hub") }
        try await Self.turnsAtOnce(shown, "a project folded") { model.fold("p") }
        try await Self.turnsAtOnce(shown, "a project opened") { model.fold("p") }
        try await Self.turnsAtOnce(shown, "leftovers opened") { model.leftoversOpen = true }
        try await Self.turnsAtOnce(shown, "leftovers folded") { model.leftoversOpen = false }
        model.unfold("hub")
        await model.showAll(.under("hub"))
        try await Self.turnsAtOnce(shown, "all the work folded") { model.unfold("hub") }
        try await Self.turnsAtOnce(shown, "another order") { stores.root.sidebar = SidebarView(side([2, 0, 1])) }
    }

    /// The same of what folds elsewhere: a group of a form, and a line of a conversation.
    @Test @MainActor func whatFoldsNeverDrawsOverWhatFollows() async throws {
        let words = { (n: Int) in ForEach(0..<n, id: \.self) { Text(verbatim: "第 \($0) 行写着一些字") } }
        let group = DisclosureGroup { words(4) } label: { Text(verbatim: "高级设置") }.disclosureGroupStyle(.row)
        for (what, folds) in [("a group", AnyView(group)), ("a line", AnyView(Fold("过程") { words(4) }))] {
            let shown = Clicked(VStack(alignment: .leading, spacing: 6) { folds; words(3) }, width: 400)
            defer { shown.window.close() }
            try await Self.turnsAtOnce(shown, what + " opened") { try shown.click(24, 9) }
            try await Self.turnsAtOnce(shown, what + " folded") { try shown.click(24, 9) }
        }
    }
}

/// A server with this work of its one conversation.
private final class WorkServer: ServedReplay {
    private let work: [JSON]
    init(_ work: [JSON]) { self.work = work }
    func answer(_ path: String) -> JSON { path.hasPrefix("/api/records") ? ["records": .array(work), "next": .null] : [:] }
    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
