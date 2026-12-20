import Foundation
import JanusBase

/// What of the person's home folder agents and MCP servers do not see (`GET/PUT /api/host-env`):
/// their HOME mirrors the person's but for a list of hidden paths, and a command can be tried both
/// ways (`POST /api/host-env/try`).
// @project-doc docs/architecture/20261217-macos_settings.md#host_env
enum HostEnv {
    /// The hidden list with `path` added (`hide`) or taken out.
    static func with(_ hidden: [String], _ path: String, hide: Bool) -> [String] {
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
        case .agent: L.text("Agent 的配置")
        case .sensitive: L.text("敏感")
        case .custom: L.text("你加的")
        }
    }
}

extension AppStore {
    /// Read the hidden list.
    func loadHostEnv() async {
        await load(self, \.hostEnv, "/api/host-env", context: L.text("读取本机环境失败")) { $0 }
    }

    /// Hide exactly `paths` from now on (`nil`: back to the defaults); the server refuses a path it
    /// cannot take.
    @discardableResult
    func hideFromAgents(_ paths: [String]?) async -> Bool {
        guard let r = await mutate(.put, "/api/host-env", ["paths": paths.map { JSON.array($0.map(JSON.init)) } ?? .null]) else { return false }
        hostEnv = .loaded(r)
        return true
    }

    /// The paths hidden now, as the list stands.
    var hostHidden: [String] { hostEnv.value?["hidden"].array.map(\.["path"].str) ?? [] }

    /// Run `command` as the person and as an agent would; the two results, or nil when it could not run.
    func tryOnHost(_ command: String) async -> JSON? {
        do {
            hostTry = try await api.post("/api/host-env/try", ["command": JSON(command)], timeout: 60)
            return hostTry
        } catch {
            fail(error)
            return nil
        }
    }
}
