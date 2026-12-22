import Foundation
import JanusBase
import JanusWire
import Observation

/// Tasks and chats read from the server a page at a time, newest first (`GET /api/records`, see
/// docs/interfaces/20261206-http_api_runs.md#run_list): a project's, the loose chats, what a Loop handed out.
/// Scrolling to the end reads the next page (`loadMore`), until there is none, so every run can be
/// reached however many there are. `refresh` reads again what is already shown, in one request, so
/// statuses stay current and new runs appear at the top.
@Observable @MainActor
package final class RecordPager {
    /// The list and its query, e.g. `/api/records?project=w1`.
    let list: String
    let pageSize: Int
    package private(set) var records: [RecordRow] = []
    /// The cursor of the next page; nil once the last page is in.
    package private(set) var next: String?
    package private(set) var loaded = false
    /// Why the last read did not come back, until one does: shown where the list goes on, with
    /// 「重试」 (`retry`), instead of a spinner that never ends.
    package private(set) var problem: Problem?
    @ObservationIgnored private let fetch: (String) async throws -> JSON
    @ObservationIgnored private var loading = false

    init(list: String, pageSize: Int = 50, fetch: @escaping (String) async throws -> JSON) {
        self.list = list
        self.pageSize = pageSize
        self.fetch = fetch
    }

    package convenience init(list: String, api: API) {
        self.init(list: list) { try await api.get($0) }
    }

    package var more: Bool { next != nil }

    /// Read the newest runs again, as many as are shown (at least a page). A failed read keeps what
    /// was shown; an unchanged list leaves the views alone.
    package func refresh() async {
        guard let page = await read(path(limit: max(pageSize, records.count), cursor: nil)) else { return }
        let fresh = page["records"].array.map(RecordRow.init)
        var merged = fresh, cursor = page["next"].string
        // One request reads at most 500: what was read further down stays, after the refreshed
        // part, and the next page is still the one after it (FL-20).
        if cursor != nil, let last = fresh.last?.id, let i = records.firstIndex(where: { $0.id == last }), i + 1 < records.count {
            let seen = Set(fresh.map { $0.id })
            merged += records[(i + 1)...].filter { !seen.contains($0.id) }
            cursor = next
        }
        if merged != records { records = merged }
        next = cursor
        loaded = true
    }

    /// Read the page after the last run shown, once at a time; nothing when all are in.
    package func loadMore() async {
        guard !loading else { return }
        loading = true
        defer { loading = false }
        while let cursor = next {
            guard let page = await read(path(limit: pageSize, cursor: cursor)) else { return }
            // A refresh in the meantime moved on: this page belongs to the old list, and whoever
            // asked for the new one's was turned away.
            guard cursor == next else { continue }
            let known = Set(records.map { $0.id })
            records += page["records"].array.map(RecordRow.init).filter { !known.contains($0.id) }
            next = page["next"].string
            return
        }
    }

    /// Read what failed again: the next page once the list is in, else the list.
    package func retry() async {
        if loaded, more { await loadMore() } else { await refresh() }
    }

    /// One page; nil when it failed (`problem` says why) or was cancelled.
    private func read(_ path: String) async -> JSON? {
        do {
            let page = try await fetch(path)
            problem = nil
            return page
        } catch {
            if !Task.isCancelled { problem = Problem.of(error).within(L.text("读取任务记录失败")) }
            return nil
        }
    }

    private func path(limit: Int, cursor: String?) -> String {
        var p = "\(list)&limit=\(min(limit, 500))"
        if let cursor { p += "&cursor=\(cursor.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? cursor)" }
        return p
    }
}
