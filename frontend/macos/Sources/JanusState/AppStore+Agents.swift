import Foundation
import JanusBase
import JanusWire

/// What the server says of the Agents and their runtimes on the global stream: a check or login
/// that moved on, and the runtimes read again.
extension AppStore {
    /// The server says an agent moved on (its check or login, `agent` on the global
    /// stream): read the setup again, and say how a check ended.
    func agentChanged(_ id: String) async {
        let before = agent(id)
        await loadSetup()
        // The server words how the check ended (`checkNote`).
        if before.flatMap(AgentPhase.of) == .checking, let c = agent(id), let note = c["checkNote"].string { show(note) }
    }

    /// Read the runtimes: when the settings page opens, and again whenever the server says one
    /// moved on (`runtimes` on the global stream). An install the person asked for confirms itself
    /// with a toast when it ends; an automatic update finishes silently. `quiet` for the
    /// background read: a failed read keeps what was shown and says nothing.
    package func loadRuntimes(quiet: Bool = false) async {
        let running = Set(runtimes["runtimes"].array.filter { RuntimeJob.State.of($0["job"]) == .running }.map { $0["id"].str })
        do {
            let a = try await api.get("/api/runtimes")
            // Read in the background: an unchanged list leaves the sidebar alone.
            if a != runtimes { runtimes = a }
            // "已自动更新" shows until a moment the server gives: read again once the soonest passes.
            let until = runtimes["runtimes"].array.compactMap { $0["line"]["autoUpdated"]["until"].double }.filter { $0 > L.nowMs() }.min()
            wake("runtimes", at: until) { [weak self] in await self?.loadRuntimes(quiet: true) }
        } catch {
            if quiet { return }
            runtimes = ["runtimes": [], "dir": ""]
            fail(error, context: L.text("读取运行组件失败"))
            return
        }
        for x in runtimes["runtimes"].array
        where running.contains(x["id"].str) && RuntimeJob.State.of(x["job"]) != .running && RuntimeJob.Action.of(x["job"]) != .auto {
            show(L.text("\(x["name"].str)：\(x["job"]["detail"].str)"))
        }
    }
}
