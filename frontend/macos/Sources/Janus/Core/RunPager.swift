import Foundation
import Observation

/// A list of runs or Solos read from the server a page at a time, newest first (`GET /api/runs`,
/// `GET /api/solos`, see docs/interfaces/20261206-http_api_runs.md#run_list): the sidebar's chats,
/// a team's run records.
/// Scrolling to the end reads the next page (`loadMore`), until there is none, so every run can be
/// reached however many there are. `refresh` reads again what is already shown, in one request, so
/// statuses stay current and new runs appear at the top.
@Observable @MainActor
final class RunPager {
    /// The list and its query, e.g. `/api/solos?kind=chat` or `/api/runs?team=w1`.
    let list: String
    let pageSize: Int
    private(set) var runs: [JSON] = []
    /// The cursor of the next page; nil once the last page is in.
    private(set) var next: String?
    private(set) var loaded = false
    @ObservationIgnored private let fetch: (String) async throws -> JSON
    @ObservationIgnored private var loading = false

    init(list: String, pageSize: Int = 50, fetch: @escaping (String) async throws -> JSON) {
        self.list = list
        self.pageSize = pageSize
        self.fetch = fetch
    }

    convenience init(list: String, api: API) {
        self.init(list: list) { try await api.get($0) }
    }

    var more: Bool { next != nil }

    /// Read the newest runs again, as many as are shown (at least a page). A failed read keeps what
    /// was shown; an unchanged list leaves the views alone.
    func refresh() async {
        guard let page = try? await fetch(path(limit: max(pageSize, runs.count), cursor: nil)) else { return }
        let fresh = page["runs"].array
        var merged = fresh, cursor = page["next"].string
        // One request reads at most 500: what was read further down stays, after the refreshed
        // part, and the next page is still the one after it (FL-20).
        if cursor != nil, let last = fresh.last?["id"].str, let i = runs.firstIndex(where: { $0["id"].str == last }), i + 1 < runs.count {
            let seen = Set(fresh.map { $0["id"].str })
            merged += runs[(i + 1)...].filter { !seen.contains($0["id"].str) }
            cursor = next
        }
        if merged != runs { runs = merged }
        next = cursor
        loaded = true
    }

    /// Read the page after the last run shown, once at a time; nothing when all are in.
    func loadMore() async {
        guard let cursor = next, !loading else { return }
        loading = true
        defer { loading = false }
        guard let page = try? await fetch(path(limit: pageSize, cursor: cursor)) else { return }
        // A refresh in the meantime moved on; this page belongs to the old list.
        guard cursor == next else { return }
        let known = Set(runs.map { $0["id"].str })
        runs += page["runs"].array.filter { !known.contains($0["id"].str) }
        next = page["next"].string
    }

    private func path(limit: Int, cursor: String?) -> String {
        var p = "\(list)&limit=\(min(limit, 500))"
        if let cursor { p += "&cursor=\(cursor.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? cursor)" }
        return p
    }
}
