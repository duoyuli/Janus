import Foundation
import JanusBase
import JanusWire

/// The settings page's Agents: configuration checks, account logins and the runtimes they
/// run on. The server does the work and says on the global stream when it moved on.
extension AppStore {
    func checkAgent(_ id: String) async {
        await mutate(.post, "/api/agents/\(id)/check", failed: L.text("没法开始检查"), then: loadSetup)
    }

    func login(_ id: String) async {
        guard await mutate(.post, "/api/agents/\(id)/login", then: loadSetup) != nil else { return }
        // The server checks the agent itself once the login ends logged in.
        show(L.text("已开始登录：按卡片上的提示操作，完成后自动检查。"))
    }

    /// The server says an agent moved on (its check or login, `agent` on the global
    /// stream): read the setup again, and say how a check ended.
    func agentChanged(_ id: String) async {
        let before = agent(id)
        await loadSetup()
        // The server words how the check ended (`checkNote`).
        if before.flatMap(AgentPhase.of) == .checking, let c = agent(id), let note = c["checkNote"].string { show(note) }
    }

    /// What an Agent's configuration on this Mac would bring in (`GET /api/agents/local-config`),
    /// for the editor's import preview.
    func localConfig(kind: String, source: String) async throws -> JSON {
        try await api.get("/api/agents/local-config?kind=\(API.q(kind))&source=\(API.q(source))")
    }

    /// The id the service suggests for a new Agent of `kind` named `name`.
    func suggestedAgentId(kind: String, name: String) async -> JSON? {
        try? await api.get("/api/agents/new-id?kind=\(API.q(kind))&name=\(API.q(name))")["id"]
    }

    /// Agent `id`'s environment text with its private values, for its editor.
    func savedEnvText(_ id: String) async -> JSON? {
        try? await api.get("/api/agents/\(API.q(id))/env")["envText"]
    }

    /// `text` with the auth's template variables it does not set yet, after what is there.
    func envTemplate(text: JSON, kind: JSON, auth: JSON) async throws -> JSON {
        try await api.post("/api/agents/env-template", ["text": text, "kind": kind, "auth": auth])["text"]
    }

    /// What employee editor `editor` shows of `draft` (`POST /api/employees/draft`), kept for the
    /// end-to-end state too; nil when it could not be read, or when the editor no longer waits for
    /// it (it went away, or its draft changed meanwhile).
    func judgeEmployeeDraft(_ draft: JSON, for editor: UUID) async -> JSON? {
        guard let j = try? await api.post("/api/employees/draft", draft), !Task.isCancelled else { return nil }
        employeeEditorJudged = (editor, j)
        return j
    }

    /// Employee editor `editor` went away: what it was told goes with it. Only its own: one editor
    /// taken down and the next put up at once (the end-to-end `employee` command does this) go out
    /// of order on a loaded Mac, and the old one's going cleared what the new one had been told,
    /// for as long as the new one stayed open.
    func employeeEditorGone(_ editor: UUID) {
        if employeeEditorJudged?.editor == editor { employeeEditorJudged = nil }
    }

    /// Called when an Agent card's runtime line goes away: the person has seen this update's word.
    func acknowledgeAutoUpdate(_ a: JSON) {
        let job = a["job"]
        guard RuntimeJob.Action.of(job) == .auto, RuntimeJob.State.of(job) == .ok, job["ended"].truthy else { return }
        autoUpdateSeen.insert(a["line"]["autoUpdated"]["key"].str)
    }

    /// Read the runtimes: when the settings page opens, and again whenever the server says one
    /// moved on (`runtimes` on the global stream). An install the person asked for confirms itself
    /// with a toast when it ends; an automatic update finishes silently. `quiet` for the
    /// background read: a failed read keeps what was shown and says nothing.
    func loadRuntimes(quiet: Bool = false) async {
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

    /// What `/api/runtimes/{id}/{action}` does with a runtime: install (the newest, or a named
    /// version; on a pinned runtime this resumes automatic updates) or switch to an installed one
    /// and pin it.
    enum RuntimeAction: String { case install, use }

    func runtimeAction(_ id: String, _ action: RuntimeAction, version: String? = nil) async {
        do { runtimes = try await api.post("/api/runtimes/\(API.q(id))/\(action.rawValue)", version.map { ["version": JSON($0)] } ?? [:]) } catch { fail(error); return }
        if action == .use, let version { show(L.text("已切到 \(version)，下个会话开始用")) }
        await loadRuntimes()
    }
}
