import Foundation
import JanusBase

/// What of the person's home folder agents and MCP servers do not see (`GET/PUT /api/host-env`):
/// their HOME mirrors the person's but for a list of hidden paths, and a command can be tried both
/// ways (`POST /api/host-env/try`).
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

    /// How a hidden path is labelled.
    static func why(_ entry: JSON) -> String {
        switch Why.of(entry) {
        case .agent: L.text("Agent 自己的配置")
        case .sensitive: L.text("敏感数据")
        case .custom: L.text("你加的")
        }
    }
}
