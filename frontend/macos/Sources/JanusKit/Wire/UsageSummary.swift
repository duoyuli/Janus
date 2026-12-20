import Foundation

// A period's usage across runs as its card shows it (`UsageSummaryCard`), worded by the service
// (`GET /api/usage`, `backend/crates/janus-agents/src/usage/view.rs`;
// docs/architecture/20261206-macos_run_page.md#usage_summary). It lists who used tokens (Agents) with
// their models. The cost the agents reported stays apart from the estimate at models.dev list prices,
// which is only for reference.

/// One Agent in the usage, or one of its models: its name, the amount drawn beside it (the estimate
/// with the tokens, or the tokens) and what hovering the amount says.
struct UsageGroup: Equatable, Identifiable {
    let name: String
    /// The reported cost beside an Agent's name, when it reported any.
    let cost: String?
    let tokens: String
    let estimate: String?
    let help: String
    var models: [UsageGroup] = []
    var id: String { name }

    init(_ j: JSON, name: String) {
        self.name = name
        cost = j["cost"].string
        tokens = j["amount"]["tokens"].str
        estimate = j["amount"]["estimate"].string
        help = j["amount"]["help"].str
        models = j["models"].array.map { UsageGroup($0, name: $0["model"].str) }
    }
}

struct UsageSummary: Equatable {
    var title: String
    /// What the summary covers and when it was made.
    var meta: [UsageLine]
    var headline: String
    var headlineCaption: String
    var headlineDetail: String
    var headlineHelp: String
    var stats: [UsageLine]
    /// The heading over the Agents: 「AGENT / 模型」, and over their amounts.
    var groupsTitle: String
    var amountTitle: String
    var groups: [UsageGroup]
    /// Token total, its parts and the cache hit rate, at the foot of the summary.
    var totalRows: [UsageLine]
    var notes: [String]
    /// The summary as plain text, for copying.
    var text: String

    /// The summary as the service words it.
    init(_ j: JSON) {
        let lines = { (k: String) in j[k].array.map { UsageLine(label: $0["label"].str, value: $0["value"].str) } }
        title = j["title"].str
        meta = lines("meta")
        headline = j["headline"].str
        headlineCaption = j["headlineCaption"].str
        headlineDetail = j["headlineDetail"].str
        headlineHelp = j["headlineHelp"].str
        stats = lines("stats")
        groupsTitle = j["groupsTitle"].str
        amountTitle = j["amountTitle"].str
        groups = j["groups"].array.map { UsageGroup($0, name: $0["name"].str) }
        totalRows = lines("totals")
        notes = j["notes"].strings
        text = j["text"].str
    }
}

/// A period the summary can cover, in the person's calendar (the service works out its days).
enum UsagePeriod: String, CaseIterable, Identifiable {
    case week, days30, thisMonth, lastMonth
    var id: String { rawValue }

    var title: String {
        switch self {
        case .week: return L.text("近 7 天")
        case .days30: return L.text("近 30 天")
        case .thisMonth: return L.text("本月")
        case .lastMonth: return L.text("上月")
        }
    }
}

extension AppStore {
    /// Fetch the model prices again (`POST /api/prices/sync`).
    func syncPrices() async throws {
        _ = try await api.post("/api/prices/sync", [:])
    }

    /// The usage over `period`, as the service writes it.
    func usageSummary(_ period: UsagePeriod) async throws -> UsageSummary {
        UsageSummary(try await api.get("/api/usage?period=\(period.rawValue)")["summary"])
    }
}
