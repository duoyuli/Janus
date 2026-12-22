import Foundation
import JanusBase

// A period's usage across runs as the settings show it (`UsageSettingsView`), worded by the service
// (`GET /api/usage`, `backend/crates/janus-agents/src/usage/view.rs`;
// docs/architecture/20261206-macos_run_page.md#usage_summary). It lists who used tokens (Agents) with
// their models. The cost the agents reported stays apart from the estimate at models.dev list prices,
// which is only for reference.

/// One Agent in the usage, or one of its models: its name, the amount drawn beside it (the estimate
/// with the tokens, or the tokens) and what hovering the amount says.
package struct UsageGroup: Equatable, Identifiable {
    /// The Agent's id, for its mark; empty for a model.
    package let agent: String
    package let name: String
    /// Its tokens, for the length of its bar; nil when none were reported.
    package let total: Int?
    /// The reported cost beside an Agent's name, when it reported any.
    package let cost: String?
    package let tokens: String
    package let estimate: String?
    package let help: String
    package var models: [UsageGroup] = []
    package var id: String { name }

    /// `j` as the summary words it, `counted` the same in numbers.
    init(_ j: JSON, name: String, counted: JSON) {
        agent = counted["id"].str
        self.name = name
        total = counted["tokens"]["total"].int
        cost = j["cost"].string
        tokens = j["amount"]["tokens"].str
        estimate = j["amount"]["estimate"].string
        help = j["amount"]["help"].str
        // The service words them in the order it counted them.
        models = zip(j["models"].array, counted["models"].array).map { UsageGroup($0, name: $0["model"].str, counted: $1) }
    }
}

package struct UsageSummary: Equatable {
    package var title: String
    /// What the summary covers and when it was made.
    package var meta: [UsageLine]
    package var headline: String
    package var headlineCaption: String
    package var headlineDetail: String
    package var headlineHelp: String
    package var stats: [UsageLine]
    /// The heading over the Agents: 「AGENT / 模型」, and over their amounts.
    package var groupsTitle: String
    package var amountTitle: String
    package var groups: [UsageGroup]
    /// Token total, its parts and the cache hit rate, at the foot of the summary.
    package var totalRows: [UsageLine]
    package var notes: [String]
    /// The summary as plain text, for copying.
    package var text: String

    /// The answer of `GET /api/usage`: the summary as the service words it, and what it counted.
    package init(_ answer: JSON) {
        let j = answer["summary"]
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
        groups = zip(j["groups"].array, answer["usage"]["agents"].array).map { UsageGroup($0, name: $0["name"].str, counted: $1) }
        totalRows = lines("totals")
        notes = j["notes"].strings
        text = j["text"].str
    }
}

/// A period the summary can cover, in the person's calendar (the service works out its days).
package enum UsagePeriod: String, CaseIterable, Identifiable {
    case week, days30, thisMonth, lastMonth
    package var id: String { rawValue }

    package var title: String {
        switch self {
        case .week: return L.text("近 7 天")
        case .days30: return L.text("近 30 天")
        case .thisMonth: return L.text("本月")
        case .lastMonth: return L.text("上月")
        }
    }
}
