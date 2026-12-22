import Foundation
import JanusBase

/// What of the person's home folder is not shared with agents and MCP servers (`GET/PUT /api/host-env`):
/// everything else is linked into their HOME, and a command can be tried both ways (`POST /api/host-env/try`).
// @project-doc docs/architecture/20261217-macos_settings.md#host_env
package enum HostEnv {
    /// The hidden list with `path` added (`hide`) or taken out.
    package static func with(_ hidden: [String], _ path: String, hide: Bool) -> [String] {
        hide ? (hidden.contains(path) ? hidden : hidden + [path]) : hidden.filter { $0 != path }
    }

    /// The hidden paths the list shows: those on this Mac, and those the person added.
    static func shown(_ hidden: [JSON]) -> [JSON] {
        hidden.filter { $0["here"].bool == true || Why.of($0) == .custom }
    }

    /// Why a path is hidden (`why` of the list, from `Why` in `backend/crates/janus-agents/src/host_env.rs`):
    /// an agent's own settings or something sensitive by default, or the person added it.
    enum Why: String, CaseIterable {
        case agent, sensitive, custom

        /// Of entry `e`; one this app does not know reads as the person's.
        static func of(_ e: JSON) -> Why { Why(rawValue: e["why"].str) ?? .custom }
    }

    /// The list as the page shows it: what `shown` leaves, under why each is on it, the person's own
    /// last, next to where more are added. A reason with nothing under it is left out.
    static func groups(_ hidden: [JSON]) -> [(why: Why, paths: [JSON])] {
        let shown = shown(hidden)
        return Why.allCases.map { why in (why, shown.filter { Why.of($0) == why }) }.filter { !$0.paths.isEmpty }
    }

    /// What a group of the list is called.
    static func title(_ why: Why) -> String {
        switch why {
        case .agent: L.text("Agent 自己的配置")
        case .sensitive: L.text("敏感数据")
        case .custom: L.text("你加的")
        }
    }
}
