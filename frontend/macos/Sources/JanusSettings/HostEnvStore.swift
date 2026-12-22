import Foundation
import JanusBase
import JanusState
import JanusWire

/// 本机环境: what of the person's home folder agents and MCP servers do not see.
@Observable @MainActor
package final class HostEnvStore {
    let root: AppStore
    let api: API

    /// What of the person's home agents do not see, as the settings page last read it.
    package var hostEnv: Loadable<JSON> = .idle
    /// The last command tried as the person and as an agent (`tryOnHost`).
    package var hostTry: JSON?

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    /// Read the hidden list.
    package func loadHostEnv() async {
        await root.load(self, \.hostEnv, "/api/host-env", context: L.text("读取本机环境失败")) { $0 }
    }

    /// Hide exactly `paths` from now on (`nil`: back to the defaults); the server refuses a path it
    /// cannot take.
    @discardableResult
    package func hideFromAgents(_ paths: [String]?) async -> Bool {
        guard let r = await root.mutate(.put, "/api/host-env", ["paths": paths.map { JSON.array($0.map(JSON.init)) } ?? .null]) else { return false }
        hostEnv = .loaded(r)
        return true
    }

    /// The paths hidden now, as the list stands.
    package var hostHidden: [String] { hostEnv.value?["hidden"].array.map(\.["path"].str) ?? [] }

    /// Run `command` as the person and as an agent would; the two results, or nil when it could not run.
    package func tryOnHost(_ command: String) async -> JSON? {
        do {
            hostTry = try await api.post("/api/host-env/try", ["command": JSON(command)], timeout: 60)
            return hostTry
        } catch {
            root.fail(error)
            return nil
        }
    }
}
