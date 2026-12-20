import AppKit
import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// Settings › Agents and 数字员工: configuration checks, account logins, the runtimes' actions,
/// the employee editor's draft, pictures and history, whole groups at once, and usage. The server
/// does the work and says on the global stream when it moved on; what it changed is the root's
/// setup, read again there.
@Observable @MainActor
package final class AgentsStore {
    let root: AppStore
    let api: API

    /// Automatic updates already shown: leaving the settings page and coming back does not show
    /// "已自动更新" again (docs/architecture/20261031-runtimes.md#update_check).
    package var autoUpdateSeen: Set<String> = []
    /// Where the popover with the line to paste into the person's own agent is open, if anywhere.
    package var agentSetupOpen: AgentSetupPlace?
    /// The environment text of the agent editor while it is open, for the end-to-end state.
    package var agentEditorEnv: String?
    /// What the server said of the draft in the digital employee editor while it is open
    /// (`POST /api/employees/draft`), for the end-to-end state, with the editor it was said to.
    package var employeeEditorJudged: (editor: UUID, judged: JSON)?
    /// The history of the digital employee being edited, while its popover shows.
    package var employeeHistory = EmployeeHistory()

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }


    func checkAgent(_ id: String) async {
        await root.mutate(.post, "/api/agents/\(id)/check", failed: L.text("没法开始检查"), then: root.loadSetup)
    }

    func login(_ id: String) async {
        guard await root.mutate(.post, "/api/agents/\(id)/login", then: root.loadSetup) != nil else { return }
        // The server checks the agent itself once the login ends logged in.
        root.show(L.text("已开始登录：按卡片上的提示操作，完成后自动检查。"))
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

    /// What `/api/runtimes/{id}/{action}` does with a runtime: install (the newest, or a named
    /// version; on a pinned runtime this resumes automatic updates) or switch to an installed one
    /// and pin it.
    package enum RuntimeAction: String { case install, use }

    func runtimeAction(_ id: String, _ action: RuntimeAction, version: String? = nil) async {
        do { root.runtimes = try await api.post("/api/runtimes/\(API.q(id))/\(action.rawValue)", version.map { ["version": JSON($0)] } ?? [:]) } catch { root.fail(error); return }
        if action == .use, let version { root.show(L.text("已切到 \(version)，下个会话开始用")) }
        await root.loadRuntimes()
    }

    package func renameEmployeeGroup(_ from: String, to: String) async {
        await root.mutate(.post, "/api/employee-groups/rename", ["from": JSON(from), "to": JSON(to)], then: root.loadSetup)
    }

    /// Put a whole group on one agent; each takes the agent's default model unless it was on it already.
    package func bindEmployeeGroup(_ group: String, agent: String) async {
        guard let bound = await root.mutate(.post, "/api/employee-groups/bind", ["group": JSON(group), "agent": JSON(agent)], then: root.loadSetup) else { return }
        root.show(L.text("\(AppStore.groupTitle(group)) 的 \(bound.array.count) 位数字员工改用 \(root.agent(agent)?["name"].str ?? agent)"))
    }

    /// Write a group's digital employees as employee files (`<id>.md`, and `<id>.png` for a picture)
    /// into a folder named after the group, inside a folder the person picks.
    func exportEmployeeGroup(_ group: String) async {
        guard let base = chooseFolder(prompt: L.text("导出到这里"), message: L.text("会在这里新建文件夹「\(group)」，每位数字员工一个 .md 文件"), create: true) else { return }
        let dir = base.appendingPathComponent(group, isDirectory: true)
        do {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let members = root.employees.filter { $0.group == group }
            for employee in members {
                let text = try await api.text("/api/employees/\(API.q(employee.id))/file")
                try text.write(to: dir.appendingPathComponent("\(employee.id).md"), atomically: true, encoding: .utf8)
                if !employee.avatar.isEmpty, let png = try? await api.data("/api/employees/\(API.q(employee.id))/avatar") {
                    try png.write(to: dir.appendingPathComponent("\(employee.id).png"))
                }
            }
            root.show(L.text("已导出 \(members.count) 位数字员工到 \(L.tilde(dir.path))"))
            NSWorkspace.shared.activateFileViewerSelecting([dir])
        } catch { root.fail(error, context: L.text("导出失败")) }
    }


    /// Show employee `id`'s history from its list.
    package func showEmployeeHistory(_ id: String) async {
        employeeHistory = EmployeeHistory(shown: true, list: .loading)
        await loadEmployeeHistory(id)
    }

    func loadEmployeeHistory(_ id: String) async {
        if let read = await Loadable.read(L.text("读取历史版本失败"), { try await api.get("/api/employees/\(API.q(id))/history") }) {
            employeeHistory.list = read
        }
    }

    /// Open `version` of employee `id` in its history, or go back to the list with none.
    package func openEmployeeVersion(_ id: String, _ version: Int?) async {
        employeeHistory.opened = version
        guard let version else { employeeHistory.revision = .idle; return }
        employeeHistory.revision = .loading
        if let read = await Loadable.read(L.text("读取历史版本失败"), { try await api.get("/api/employees/\(API.q(id))/history/\(version)") }),
           employeeHistory.opened == version {
            employeeHistory.revision = read
        }
    }

    /// Put `version` of employee `id` back: it is saved as a new version, and the editor showing
    /// the employee as it was closes.
    package func restoreEmployee(_ id: String, version: Int) async {
        guard await root.mutate(.post, "/api/employees/\(API.q(id))/history/\(version)/restore", failed: L.text("恢复历史版本失败"),
                           then: { await self.root.loadSetup() }) != nil else { return }
        employeeHistory = EmployeeHistory()
        root.closeEmployeeEditor()
        root.show(L.text("已恢复到第 \(version) 版"))
    }


    /// Fetch the model prices again (`POST /api/prices/sync`).
    func syncPrices() async throws {
        _ = try await api.post("/api/prices/sync", [:])
    }

    /// The usage over `period`, as the service writes it.
    func usageSummary(_ period: UsagePeriod) async throws -> UsageSummary {
        UsageSummary(try await api.get("/api/usage?period=\(period.rawValue)")["summary"])
    }

    /// Give a digital employee its own picture (the image file as chosen; the service crops it
    /// square), or take it back to its initials.
    package func setAvatar(_ employee: String, image: Data?) async throws {
        let path = "/api/employees/\(API.q(employee))/avatar"
        if let image { _ = try await api.put(path, ["data": JSON(image.base64EncodedString())]) } else { try await api.delete(path) }
        await root.loadSetup()
    }

    /// Take (`adopt`) or decline the newer default text of a field the person edited on a default
    /// digital employee. Returns the employee as saved.
    func seedChoice(_ employee: String, _ field: String, adopt: Bool) async throws -> JSON {
        let saved = try await api.post("/api/employees/\(employee)/seed", ["field": JSON(field), "adopt": JSON(adopt)])
        await root.loadSetup()
        return saved
    }
}
