import Foundation

/// The settings page's Agents: configuration checks, account logins and the ACP adapters they
/// run on. The server does the work and says on the global stream when it moved on.
extension AppStore {
    func testConnection(_ id: String) async {
        do { _ = try await api.post("/api/connections/\(id)/test") } catch { show(L.text("没法开始检查：\(error.localizedDescription)")); return }
        await loadSetup()
    }

    func login(_ id: String) async {
        do { _ = try await api.post("/api/connections/\(id)/login") } catch { show(error.localizedDescription); return }
        show(L.text("已开始登录：按卡片上的提示操作，完成后自动检查。"))
        loggingIn.insert(id)
        await loadSetup()
    }

    /// The server says a connection moved on (its check or login, `connection` on the global
    /// stream): read the setup again, say how a check ended, and check an account just logged in.
    func connectionChanged(_ id: String) async {
        let before = connection(id)
        await loadSetup()
        guard let c = connection(id) else { loggingIn.remove(id); return }
        // The server words how the check ended (`checkNote`).
        if before.flatMap(CheckStatus.of) == .testing, let note = c["checkNote"].string { show(note) }
        if loggingIn.contains(id) && LoginState.of(c) != .running {
            loggingIn.remove(id)
            if c["loggedIn"].truthy { await testConnection(id) }
        }
    }

    /// What an Agent's configuration on this Mac would bring in (`GET /api/local-config`), for the
    /// editor's import preview.
    func localConfig(kind: String, source: String) async throws -> JSON {
        try await api.get("/api/local-config?kind=\(API.q(kind))&source=\(API.q(source))")
    }

    /// The id the service suggests for a new Agent of `kind` named `name`.
    func suggestedAgentId(kind: String, name: String) async -> JSON? {
        try? await api.get("/api/agent-id?kind=\(API.q(kind))&name=\(API.q(name))")["id"]
    }

    /// Connection `id`'s environment text with its private values, for its editor.
    func savedEnvText(_ id: String) async -> JSON? {
        try? await api.get("/api/connections/\(API.q(id))/env")["envText"]
    }

    /// `text` with the auth's template variables it does not set yet, after what is there.
    func envTemplate(text: JSON, kind: JSON, auth: JSON) async throws -> JSON {
        try await api.post("/api/agent-env/template", ["text": text, "kind": kind, "auth": auth])["text"]
    }

    /// What the digital employee editor shows of draft `r` (`POST /api/roles/draft`), kept for the
    /// end-to-end state too; nil when it could not be read.
    func judgeRoleDraft(_ r: JSON) async -> JSON? {
        guard let j = try? await api.post("/api/roles/draft", r) else { return nil }
        roleEditorJudged = j
        return j
    }

    /// Called when an Agent card's runtime line goes away: the person has seen this update's word.
    func acknowledgeAutoUpdate(_ a: JSON) {
        let job = a["job"]
        guard AdapterJob.Action.of(job) == .auto, AdapterJob.State.of(job) == .ok, job["ended"].truthy else { return }
        autoUpdateSeen.insert(a["line"]["autoUpdated"]["key"].str)
    }

    /// Read the adapters: when the settings page opens, and again whenever the server says one
    /// moved on (`adapters` on the global stream). An install the person asked for confirms itself
    /// with a toast when it ends; an automatic update finishes silently. `quiet` for the
    /// background read: a failed read keeps what was shown and says nothing.
    func loadAdapters(quiet: Bool = false) async {
        let running = Set(adapters["adapters"].array.filter { AdapterJob.State.of($0["job"]) == .running }.map { $0["id"].str })
        do {
            let a = try await api.get("/api/adapters")
            // Read in the background: an unchanged list leaves the sidebar alone.
            if a != adapters { adapters = a }
            // "已自动更新" shows until a moment the server gives: read again once the soonest passes.
            let until = adapters["adapters"].array.compactMap { $0["line"]["autoUpdated"]["until"].double }.filter { $0 > L.nowMs() }.min()
            wake("adapters", at: until) { [weak self] in await self?.loadAdapters(quiet: true) }
        } catch {
            if quiet { return }
            adapters = ["adapters": [], "dir": ""]
            show(L.text("读取运行组件失败：\(error.localizedDescription)"))
            return
        }
        for x in adapters["adapters"].array
        where running.contains(x["id"].str) && AdapterJob.State.of(x["job"]) != .running && AdapterJob.Action.of(x["job"]) != .auto {
            show(L.text("\(x["name"].str)：\(x["job"]["detail"].str)"))
        }
    }

    /// What `/api/adapters/{id}/{action}` does with an adapter: install (the newest, or a named
    /// version; on a pinned adapter this resumes automatic updates) or switch to an installed one
    /// and pin it.
    enum AdapterAction: String { case install, use }

    func adapterAction(_ id: String, _ action: AdapterAction, version: String? = nil) async {
        do { adapters = try await api.post("/api/adapters/\(API.q(id))/\(action.rawValue)", version.map { ["version": JSON($0)] } ?? [:]) } catch { show(error.localizedDescription); return }
        if action == .use, let version { show(L.text("已切到 \(version)，下个会话开始用")) }
        await loadAdapters()
    }
}
