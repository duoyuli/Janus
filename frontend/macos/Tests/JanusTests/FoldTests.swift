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
    /// How large the part is, in points, in which `a` and `b` differ, the bar at the bottom (`Turning`) left out; none where
    /// they are the same.
    fileprivate static func differ(_ a: NSBitmapImageRep, _ b: NSBitmapImageRep) throws -> CGSize {
        let (p, q) = (try #require(a.bitmapData), try #require(b.bitmapData)), row = a.bytesPerRow, bytes = a.bitsPerPixel / 8
        let rows = (0..<a.pixelsHigh - Int(Turning.bar) * a.pixelsWide / Int(a.size.width)).filter { memcmp(p + $0 * row, q + $0 * row, row) != 0 }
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

    /// A view with a bar under it that runs across for as long as anything of the app moves: how far it got tells
    /// from a picture when that was taken, however slow the machine is.
    @MainActor fileprivate final class Turning {
        nonisolated static let bar: CGFloat = 4

        @Observable fileprivate final class Bar { var across = false }

        private struct Page<V: View>: View {
            let view: V, bar: Bar, height: CGFloat
            var body: some View {
                VStack(spacing: 0) {
                    view.frame(height: height - Turning.bar, alignment: .top)
                    Color.black.scaleEffect(x: bar.across ? 1 : 0, anchor: .leading).animation(Motion.quick(false), value: bar.across).frame(height: Turning.bar)
                }
            }
        }

        let shown: Clicked
        private let bar = Bar()

        init(_ view: some View, width: CGFloat, height: CGFloat = 400) {
            shown = Clicked(Page(view: view, bar: bar, height: height), width: width, height: height)
        }

        /// Whether the bar in `picture` is on its way.
        private func underway(_ picture: NSBitmapImageRep) throws -> Bool {
            let y = picture.pixelsHigh - 2, ends = [2, picture.pixelsWide - 3]
            let dark = try ends.map { x in try #require(picture.colorAt(x: x, y: y)).alphaComponent > 0.5 }
            return dark[0] != dark[1]
        }

        /// What it looks like as `act` changes it, from right after until nothing moves any more. Each picture is as it
        /// was or as it comes to be, but for the arrow that turns: a row that fades where the next one already slides in
        /// is neither. True when one of them was taken on the way.
        private func turnsAtOnce(_ what: String, _ act: () async throws -> Void) async throws -> Bool {
            await shown.settle()
            let before = try shown.picture()
            try await act()
            bar.across.toggle()
            var during: [NSBitmapImageRep] = []
            let since = ContinuousClock.now
            repeat {
                during.append(try shown.picture())
                try await Task.sleep(for: .milliseconds(8))
            } while try underway(during.last!) || ContinuousClock.now - since < .milliseconds(260)
            await shown.settle()
            let after = try shown.picture()
            #expect(try RealWindow.differ(before, after).height > 40, "\(what): it folds")
            for (i, picture) in during.enumerated() {
                let (was, comes) = (try RealWindow.differ(picture, before), try RealWindow.differ(picture, after))
                #expect([was, comes].contains { $0.width <= 20 && $0.height <= 20 }, "\(what), picture \(i) of \(during.count): \(was) from what it was, \(comes) from what it comes to")
            }
            return try during.contains(where: underway)
        }

        /// `act` and what takes it back, each seen on the way: one that a busy machine took no such picture of is done again.
        func turnsAtOnce(_ what: String, _ act: () async throws -> Void, back: () async throws -> Void) async throws {
            var seen = (false, false)
            for _ in 0..<20 where !(seen.0 && seen.1) {
                let (there, again) = (try await turnsAtOnce(what, act), try await turnsAtOnce(what + ", back", back))
                seen = (seen.0 || there, seen.1 || again)
            }
            #expect(seen.0 && seen.1, "\(what): no picture was taken on the way in 20 times: \(seen)")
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
        let turning = Turning(HStack(spacing: 0) { Sidebar(stores: stores); Color.clear }, width: 400, height: 900)
        defer { turning.shown.window.close() }
        try await turning.turnsAtOnce("work opened") { model.unfold("hub") } back: { model.unfold("hub") }
        try await turning.turnsAtOnce("a project folded") { model.fold("p") } back: { model.fold("p") }
        try await turning.turnsAtOnce("leftovers opened") { model.leftoversOpen = true } back: { model.leftoversOpen = false }
        model.unfold("hub")
        await model.showAll(.under("hub"))
        try await turning.turnsAtOnce("all the work folded") { model.unfold("hub") } back: {
            model.unfold("hub")
            await model.showAll(.under("hub"))
        }
        try await turning.turnsAtOnce("another order") { stores.root.sidebar = SidebarView(side([2, 0, 1])) } back: { stores.root.sidebar = SidebarView(side([0, 1, 2])) }
    }

    /// The same of what folds elsewhere: a group of a form, and a line of a conversation.
    @Test @MainActor func whatFoldsNeverDrawsOverWhatFollows() async throws {
        let words = { (n: Int) in ForEach(0..<n, id: \.self) { Text(verbatim: "第 \($0) 行写着一些字") } }
        let group = DisclosureGroup { words(4) } label: { Text(verbatim: "高级设置") }.disclosureGroupStyle(.row)
        for (what, folds) in [("a group", AnyView(group)), ("a line", AnyView(Fold("过程") { words(4) }))] {
            let turning = Turning(VStack(alignment: .leading, spacing: 6) { folds; words(3) }, width: 400)
            defer { turning.shown.window.close() }
            try await turning.turnsAtOnce(what + " opened") { try turning.shown.click(24, 9) } back: { try turning.shown.click(24, 9) }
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
