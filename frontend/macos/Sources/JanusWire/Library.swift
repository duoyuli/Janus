import Foundation
import JanusBase

/// The resource library as the service lists it: its skills by group and in the catalog's order.
/// What the screens say about each item and source is the service's (`setup_view::library`).
// @project-doc docs/domains/20261116-resource_library.md#model
package enum Library {
    /// A library skill's SKILL.md as it is now (`GET /api/library/resources/{id}`).
    package static func skillText(_ api: API, id: String) async throws -> String {
        try await api.get("/api/library/resources/\(API.q(id))")["content"].str
    }

    /// Skills grouped by where they came from, as the server folds them (`skillGroups` of
    /// `GET /api/library`): each GitHub source, then each local folder, then the ones written in
    /// Janus. A group names its skills by id; `skills` gives them.
    package static func skillGroups(_ library: JSON?, skills: [JSON]) -> [SkillGroup] {
        (library?["skillGroups"].array ?? []).map { g in
            let origin: SkillGroup.Origin = switch g["type"].str {
            case "source": .source(g["source"].str)
            case "folder": .folder(g["path"].str)
            default: .created
            }
            let items = g["items"].strings.compactMap { id in skills.first { $0["id"].str == id } }
            return SkillGroup(origin: origin, items: items)
        }
    }

    /// The skills in the order the router's catalog lists them, as the server says
    /// (`skillRouter.order`: the most read first, then by name).
    // @project-doc docs/domains/20261116-resource_library.md#skill_router
    package static func catalogOrder(_ library: JSON?, skills: [JSON]) -> [JSON] {
        (library?["skillRouter"]["order"].strings ?? []).compactMap { id in skills.first { $0["id"].str == id } }
    }

    /// Whether the router's catalog is too large to list every skill, so the agent searches it
    /// by keyword (`skillRouter.catalog` of `GET /api/library`).
    package static func searched(_ library: JSON?) -> Bool { Catalog(rawValue: library?["skillRouter"]["catalog"].str ?? "") == .search }

    /// How the router's catalog gives the agent the skills: all listed, or searched by keyword.
    enum Catalog: String, CaseIterable {
        case list, search
    }

    /// How an agent reaches an MCP server (`McpServer` in `backend/crates/janus-library/src/mcp/mod.rs`, its
    /// `transport`): a command Janus starts, or a remote server Janus connects to.
    package enum Transport: String, CaseIterable {
        case stdio, http, sse

        /// Library item `i`'s; nil for a skill or one this app does not know.
        package static func of(_ i: JSON) -> Transport? { Transport(rawValue: i["server"]["transport"].str) }
    }

    /// Where a library item came from (`Origin` in `backend/crates/janus-library/src/lib.rs`, its `type`).
    package enum Origin: String, CaseIterable {
        case created, folder, git

        /// Library item `i`'s; nil for one this app does not know.
        package static func of(_ i: JSON) -> Origin? { Origin(rawValue: i["origin"]["type"].str) }
    }

    /// How much a skill has been used: the service's words (`usageText`), and when it was last
    /// read, e.g. "被 3 个会话读过 · 最近一次：2 小时前".
    // @project-doc docs/domains/20261116-resource_library.md#skill_uses
    package static func usage(_ item: JSON, now: Double) -> String {
        let last = item["uses"]["lastAt"].double.map { " · " + L.text("最近一次：\(L.ago($0, now))") } ?? ""
        return item["usageText"].str + last
    }
}

/// Skills that came from the same place, folded together on the library's Skill tab.
package struct SkillGroup: Identifiable {
    package enum Origin: Hashable {
        /// A GitHub source, by its id.
        case source(String)
        /// A local folder the skills were copied out of.
        case folder(String)
        /// Written in Janus.
        case created
    }

    package let origin: Origin
    package var items: [JSON]

    package var id: Origin { origin }
}
