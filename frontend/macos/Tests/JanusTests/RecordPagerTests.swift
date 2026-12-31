import AppKit
@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

/// What `GET /api/records?loose=1` answers for `path` with the records `ids`, newest first, paged by
/// the cursor the server gives.
private func page(_ ids: [String], _ path: String) -> JSON {
    let q = URLComponents(string: path)!.queryItems ?? []
    let limit = Int(q.first { $0.name == "limit" }?.value ?? "50")!
    let start = q.first { $0.name == "cursor" }?.value.flatMap { c in ids.firstIndex(of: String(c.split(separator: ":")[1])).map { $0 + 1 } } ?? 0
    let page = Array(ids[start..<min(start + limit, ids.count)])
    let next: JSON = start + limit < ids.count ? JSON("0:\(page.last!)") : .null
    return ["records": .array(page.map { ["id": JSON($0), "owner": "solo", "title": JSON($0)] }), "next": next]
}

/// `total` records, newest first.
private func records(_ total: Int) -> [String] { (0..<total).map { String(format: "r%03d", total - 1 - $0) } }

/// A stand-in for the list of `total` records, which notes what is asked.
@MainActor private final class FakeRecords {
    var ids: [String]
    var asked: [String] = []
    init(_ total: Int) { ids = records(total) }

    func get(_ path: String) async throws -> JSON {
        asked.append(path)
        return page(ids, path)
    }
}

/// Scrolling to the end reads page after page until every record is in, each once, newest first; a
/// refresh reads the shown ones again in one request and puts a new record on top.
@MainActor @Test func everyRecordIsReachedByScrolling() async {
    let fake = FakeRecords(120)
    let pager = RecordPager(list: "/api/records?loose=1", pageSize: 50) { try await fake.get($0) }
    await pager.refresh()
    #expect(pager.records.count == 50 && pager.more)
    await pager.loadMore()
    await pager.loadMore()
    #expect(pager.records.count == 120 && !pager.more)
    #expect(pager.records.map(\.id) == fake.ids)
    await pager.loadMore()
    #expect(fake.asked.count == 3, "nothing is read past the last page")

    fake.ids.insert("r999", at: 0)
    await pager.refresh()
    #expect(pager.records.first?.id == "r999")
    #expect(fake.asked.last?.contains("limit=120") == true, "what is shown is read again in one request")
}

/// Past 500 rows a refresh reads the first 500 again and keeps the rest it had, so the list does not
/// shrink, and scrolling on still reaches the end (FL-20).
@MainActor @Test func aRefreshKeepsWhatWasReadPast500() async {
    let fake = FakeRecords(600)
    let pager = RecordPager(list: "/api/records?loose=1", pageSize: 50) { try await fake.get($0) }
    await pager.refresh()
    for _ in 0..<10 { await pager.loadMore() }
    #expect(pager.records.count == 550)
    await pager.refresh()
    #expect(pager.records.count == 550, "nothing read is dropped")
    #expect(fake.asked.last?.contains("limit=500") == true)
    await pager.loadMore()
    #expect(pager.records.count == 600 && !pager.more)
    #expect(pager.records.map(\.id) == fake.ids)
}

/// A page that does not come back says why and is read again on 「重试」, instead of the list
/// spinning at its end for good.
@MainActor @Test func aFailedPageSaysSoAndIsReadAgain() async {
    let fake = FakeRecords(120)
    var down = false
    let pager = RecordPager(list: "/api/records?loose=1", pageSize: 50) { path in
        if down { throw APIError(status: 0, message: "refused") }
        return try await fake.get(path)
    }
    await pager.refresh()
    down = true
    await pager.loadMore()
    #expect(pager.problem != nil && pager.records.count == 50 && pager.more)
    down = false
    await pager.retry()
    #expect(pager.problem == nil && pager.records.count == 100)
}

/// A page that a refresh overtook is dropped, and the one that now comes next is read in its place.
@MainActor @Test func aPageARefreshOvertookIsReadAgain() async {
    let fake = FakeRecords(120)
    var pager: RecordPager!
    var overtaken = false
    pager = RecordPager(list: "/api/records?loose=1", pageSize: 50) { path in
        if path.contains("cursor"), !overtaken {
            overtaken = true
            fake.ids.insert(contentsOf: (0..<50).map { String(format: "s%03d", 49 - $0) }, at: 0)
            await pager.refresh()
        }
        return try await fake.get(path)
    }
    await pager.refresh()
    await pager.loadMore()
    #expect(pager.records.map(\.id) == Array(fake.ids.prefix(100)))
}

/// A server with nothing but these records.
private final class RecordsServer: ServedReplay, @unchecked Sendable {
    private let lock = NSLock()
    private var ids: [String], heard: [String] = []
    init(_ ids: [String]) { self.ids = ids }
    var asked: [String] { lock.withLock { heard } }
    func now(_ ids: [String]) { lock.withLock { self.ids = ids } }
    func answer(_ path: String) -> JSON {
        lock.withLock {
            guard path.hasPrefix("/api/records") else { return [:] }
            heard.append(path)
            return page(ids, path)
        }
    }
    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}

/// All a conversation handed out is listed under it once asked for, and follows what changes; folded and
/// opened again it starts with the latest, and once all of it is gone nothing is asked any more.
@MainActor @Test func allAConversationHandedOutIsListedUnderIt() async {
    let server = RecordsServer(records(14)), side = AppStores.forTests(API(replay: server)).sidebar
    let latest = (4..<14).reversed().map { RecordRow(["id": JSON(String(format: "r%03d", $0))]) }
    let shown = { side.shown(.under("hub"), listed: latest).map(\.id) }
    side.unfold("hub")
    #expect(shown() == latest.map(\.id) && server.asked.isEmpty)
    await side.showAll(.under("hub"))
    #expect(shown() == records(14) && server.asked.allSatisfy { $0.contains("chat=hub&") })
    server.now(records(15))
    await side.listsRead()
    #expect(shown() == records(15), "a new one comes on top, each is there once")

    side.unfold("hub")
    side.unfold("hub")
    #expect(side.unfolded.contains("hub") && shown() == latest.map(\.id))
    side.unfold("hub")

    await side.showAll(.under("hub"))
    server.now([])
    await side.listsRead()
    #expect(side.whole.isEmpty)
}

/// What cannot be read leaves the latest where they are, with why.
@MainActor @Test func whatAConversationHandedOutStaysWhenTheRestIsNotRead() async {
    let side = AppStores.forTests().sidebar, latest = [RecordRow(["id": "w1"])]
    await side.showAll(.under("hub"))
    #expect(side.whole[.under("hub")]?.problem != nil && side.shown(.under("hub"), listed: latest) == latest)
}

/// A group of the sidebar that lists everything reads on for as long as its end is in view, not only
/// when it comes into view: it stopped after the second page, turning for good. Out of view,
/// nothing is read.
@MainActor @Test func theSidebarReadsOnWhileTheEndIsInView() async throws {
    let ids = records(400)
    let stores = AppStores.forTests(API(replay: RecordsServer(ids)))
    await stores.sidebar.showAll(.loose)
    let pager = try #require(stores.sidebar.whole[.loose])
    #expect(pager.records.count == 50)
    // Taller than two pages.
    let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 900, height: 4000), styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    let host = NSHostingView(rootView: HStack(spacing: 0) { Sidebar(stores: stores); Color.clear })
    window.contentView = host
    func settled() async throws -> Int {
        var last = (count: 0, times: 0)
        while last.times < 10 {
            host.layoutSubtreeIfNeeded()
            try await Task.sleep(for: .milliseconds(20))
            last = pager.records.count == last.count ? (last.count, last.times + 1) : (pager.records.count, 0)
        }
        return last.count
    }
    let filled = try await settled()
    #expect(filled > 100 && filled < 250, "it fills the view and stops there: \(filled)")

    func scroller(_ v: NSView) -> NSScrollView? { v as? NSScrollView ?? v.subviews.lazy.compactMap(scroller).first }
    let scroll = try #require(scroller(host))
    for _ in 0..<12 where pager.more {
        let end = (scroll.documentView?.frame.height ?? 0) - scroll.contentView.bounds.height
        scroll.contentView.scroll(to: CGPoint(x: 0, y: end))
        scroll.reflectScrolledClipView(scroll.contentView)
        _ = try await settled()
    }
    #expect(pager.records.map(\.id) == ids, "scrolled to its end again and again, all of it is read")
}
