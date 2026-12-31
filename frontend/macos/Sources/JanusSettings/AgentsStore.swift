import AppKit
import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// Settings › Agent, 数字员工和团队 and 用量: configuration checks, account logins, the runtimes'
/// actions, the digital employees as they are changed, their pictures and history, who is archived
/// and 招聘顾问's suggestions, whole groups at once, and usage. The server does the work and says on
/// the global stream when it moved on; what it changed is the root's setup, read again there.
@Observable @MainActor
package final class AgentsStore {
    let root: AppStore
    let api: API

    /// Automatic updates already shown: leaving the settings page and coming back does not show
    /// "已自动更新" again.
    package var autoUpdateSeen: Set<String> = []
    /// Where the popover with the line to paste into the person's own agent is open, if anywhere.
    package var agentSetupOpen: AgentSetupPlace?
    /// The environment text of the agent editor while it is open, for the end-to-end state.
    package var agentEditorEnv: String?
    /// The changes to each digital employee, by id, as far as they were looked at.
    @ObservationIgnored private var edits: [String: EmployeeEdit] = [:]
    /// The digital employee on screen, in the page or in the sheet of a new one, for the end-to-end state.
    package private(set) var employeeEdit: EmployeeEdit?
    /// The history of the digital employee on screen, while it shows in place of the form.
    package var employeeHistory = EmployeeHistory()
    /// Who the list is asked to show (`AgentsStore+List.swift`).
    package var filter = EmployeeFilter()
    /// 招聘顾问's suggestions for the list (`GET /api/employees/tidy`); null while there are none.
    package var tidy: JSON = .null

    /// The default faces a picture can be chosen from, once the picker asked for them.
    private(set) var faces: [Face] = []

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    // MARK: Agents

    func checkAgent(_ id: String) async {
        await root.mutate(.post, "/api/agents/\(id)/check", failed: L.text("没法开始检查"), then: root.loadSetup)
    }

    /// Sign Agent `id` in. An account every Agent of its kind shares on this Mac is changed only once
    /// the person agreed to what the server says that does (`loginLine.confirm`).
    package func login(_ id: String) async {
        let asks = root.agent(id)?["loginLine"]["confirm"] ?? .null
        if asks.exists, !root.services.effects.ask(question(asks["title"].str, asks["text"].str, ok: asks["ok"].str, destructive: false)) { return }
        guard await root.mutate(.post, "/api/agents/\(id)/login", ["confirmed": JSON(asks.exists)], then: root.loadSetup) != nil else { return }
        // The server checks the agent itself once the login ends logged in.
        root.show(L.text("已开始登录：在打开的浏览器里完成，之后自动检查。"))
    }

    package func cancelLogin(_ id: String) async {
        await root.mutate(.post, "/api/agents/\(id)/login/cancel", then: root.loadSetup)
    }

    /// Agent `id`'s quota is back, the person says: it is not warned about until it runs out again.
    func quotaBack(_ id: String) async {
        await root.mutate(.post, "/api/agents/\(API.q(id))/quota/clear", then: root.loadSetup)
    }

    /// Gets the program Codex Agents operate this Mac with again; their lines follow the stream.
    func prepareComputerUse() async {
        await root.mutate(.post, "/api/computer-use/prepare", failed: L.text("没法重新准备操作电脑的程序"), then: root.loadSetup)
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

    /// Called when an Agent's runtime leaves the page: the person has seen this update's word.
    func acknowledgeAutoUpdate(_ a: JSON) {
        let job = a["job"]
        guard RuntimeJob.Action.of(job) == .auto, RuntimeJob.State.of(job) == .ok, job["ended"].truthy else { return }
        autoUpdateSeen.insert(a["line"]["autoUpdated"]["key"].str)
    }

    /// What `/api/runtimes/{id}/{action}` does with a runtime: install (the newest, or a named
    /// version; on a pinned runtime this resumes automatic updates), download the current version
    /// again, or switch to an installed one and pin it.
    package enum RuntimeAction: String { case install, reinstall, use }

    /// Entry `item` of runtime `id`'s version menu, chosen.
    package func chooseVersion(_ item: JSON, of id: String) async {
        guard let action = RuntimeAction(rawValue: item["action"].str) else { return }
        await runtimeAction(id, action, version: item["version"].string)
    }

    func runtimeAction(_ id: String, _ action: RuntimeAction, version: String? = nil) async {
        do { root.runtimes = try await api.post("/api/runtimes/\(API.q(id))/\(action.rawValue)", version.map { ["version": JSON($0)] } ?? [:]) } catch { root.fail(error); return }
        if action == .use, let version { root.show(L.text("已切到 \(version)，下个会话开始用")) }
        await root.loadRuntimes()
    }

    // MARK: Digital employees

    /// The changes to `employee`, begun now if there are none yet.
    package func edit(of employee: Employee) -> EmployeeEdit {
        if let edit = edits[employee.id] { return edit }
        let edit = EmployeeEdit(employee.json)
        edits[employee.id] = edit
        return edit
    }

    /// The setup was read again: every change follows the record it was made to, and those to
    /// someone deleted go.
    func followEmployees() {
        for (id, edit) in edits {
            if let now = root.employee(id) { edit.follow(now.json) } else { edits[id] = nil }
        }
    }

    /// `edit` is on screen from now on, or no longer: one that comes and one that goes can swap
    /// their order, so only the one that is there is taken away.
    func shows(_ edit: EmployeeEdit) { employeeEdit = edit }
    func hides(_ edit: EmployeeEdit) { if employeeEdit === edit { employeeEdit = nil } }

    /// Ask the server about `edit`'s draft; an answer to one changed meanwhile is dropped.
    func judge(_ edit: EmployeeEdit) async {
        guard let j = try? await api.post("/api/employees/draft", edit.draft), !Task.isCancelled else { return }
        edit.judged = j
    }

    /// Save `edit` with its picture: the employee as saved, or nil when it was refused.
    func save(_ edit: EmployeeEdit) async -> JSON? {
        edit.saving = true
        defer { edit.saving = false }
        do {
            let saved = try await root.save(.employees, edit.draft)
            let id = saved["id"].str
            // The record has the rest from here on, whatever comes of the picture.
            let picture = edit.picture
            edit.settle(root.employee(id)?.json ?? saved)
            do {
                if let picture { try await setAvatar(id, image: picture) }
            } catch {
                edit.picture = picture
                throw error
            }
            if let now = root.employee(id) { edit.follow(now.json) }
            root.show(L.text("已保存数字员工 \(saved["name"].str)"))
            return saved
        } catch {
            root.fail(error)
            return nil
        }
    }

    /// Take employee `id` out of use, or back. The server refuses one still in a preset, a project
    /// or a Loop, and says which.
    package func archive(_ id: String, _ out: Bool) async {
        guard await root.mutate(.post, "/api/employees/\(API.q(id))/\(out ? "archive" : "unarchive")", then: root.loadSetup) != nil else { return }
        let name = root.employee(id)?.name ?? ""
        root.show(out ? L.text("\(name)归档了，随时能恢复") : L.text("\(name)回来了"))
    }

    /// 招聘顾问's suggestions for the list, as they stand.
    package func loadTidy() async {
        await root.refresh(self, \.tidy, "/api/employees/tidy", context: L.text("读取整理建议失败")) { $0 }
    }

    /// Do suggestion `n` of the list, or let it go.
    package func settleTidy(_ n: Int, accept: Bool) async {
        if let r = await root.mutate(.post, "/api/employees/tidy/\(n)", ["accept": JSON(accept)], then: { await self.root.loadSetup(); await self.loadTidy() }),
           let text = r["text"].string { root.show(text) }
    }

    /// Have 招聘顾问 look through the list, in a chat of its own; what it suggests shows over the list.
    func askTidy() async {
        guard let r = await root.mutate(.post, "/api/employees/tidy/ask") else { return }
        await root.loadRuns()
        root.open(.record(r["id"].str, .solo))
    }

    package func renameEmployeeGroup(_ from: String, to: String) async {
        await root.mutate(.post, "/api/employee-groups/rename", ["from": JSON(from), "to": JSON(to)], then: root.loadSetup)
    }

    /// Put a whole group on one agent; each takes the agent's default model unless it was on it already.
    package func bindEmployeeGroup(_ group: String, agent: String) async {
        guard let bound = await root.mutate(.post, "/api/employee-groups/bind", ["group": JSON(group), "agent": JSON(agent)], then: root.loadSetup) else { return }
        root.show(L.text("\(AppStore.groupTitle(group)) 的 \(bound.array.count) 位数字员工改用 \(root.agent(agent)?["name"].str ?? agent)"))
    }

    /// Write a group's digital employees as employee files into a folder named after the group, inside
    /// a folder the person picks.
    func exportEmployeeGroup(_ group: String) async {
        guard let base = chooseFolder(prompt: L.text("导出到这里"), message: L.text("会在这里新建文件夹「\(group)」，每位数字员工一个 .md 文件"), create: true) else { return }
        let dir = base.appendingPathComponent(group, isDirectory: true)
        await export(root.employees.filter { $0.group == group }, to: dir, showing: dir)
    }

    /// Write one digital employee as a file into a folder the person picks.
    func exportEmployee(_ employee: Employee) async {
        guard let dir = chooseFolder(prompt: L.text("导出到这里"), message: L.text("会在这里写一个 .md 文件，有头像图片的再加一张图片"), create: true) else { return }
        await export([employee], to: dir, showing: dir.appendingPathComponent("\(employee.id).md"))
    }

    /// `<id>.md` for each, and `<id>.png` for a picture, in `dir`, made when it is not there; Finder
    /// then shows `written`.
    private func export(_ employees: [Employee], to dir: URL, showing written: URL) async {
        do {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            for employee in employees {
                let text = try await api.text("/api/employees/\(API.q(employee.id))/file")
                try text.write(to: dir.appendingPathComponent("\(employee.id).md"), atomically: true, encoding: .utf8)
                if !employee.avatar.isEmpty, let png = try? await api.data("/api/employees/\(API.q(employee.id))/avatar") {
                    try png.write(to: dir.appendingPathComponent("\(employee.id).png"))
                }
            }
            root.show(L.text("已导出 \(employees.count) 位数字员工到 \(L.tilde(dir.path))"))
            root.services.effects.reveal(written)
        } catch { root.fail(error, context: L.text("导出失败")) }
    }

    /// Show employee `id`'s history from its list.
    package func showEmployeeHistory(_ id: String) async {
        employeeHistory = EmployeeHistory(of: id, shown: true, list: employeeHistory.of == id ? employeeHistory.list : .idle)
        await loadEmployeeHistory(id)
    }

    /// Employee `id` came on screen: their versions, for the one they are at.
    func openEmployee(_ id: String) async {
        employeeHistory = EmployeeHistory(of: id)
        await loadEmployeeHistory(id)
    }

    func loadEmployeeHistory(_ id: String) async {
        if let read = await Loadable.read(L.text("读取历史版本失败"), { try await api.get("/api/employees/\(API.q(id))/history") }),
           employeeHistory.of == id {
            employeeHistory.list = read
        }
    }

    /// Open `version` of employee `id` in its history, or go back to the list with none.
    package func openEmployeeVersion(_ id: String, _ version: Int?) async {
        employeeHistory.opened = version
        guard let version else { employeeHistory.revision = .idle; return }
        employeeHistory.revision = .loading
        if let read = await Loadable.read(L.text("读取历史版本失败"), { try await api.get("/api/employees/\(API.q(id))/history/\(version)") }),
           employeeHistory.of == id, employeeHistory.opened == version {
            employeeHistory.revision = read
        }
    }

    /// Put `version` of employee `id` back: it is saved as a new version, and the form shows it.
    package func restoreEmployee(_ id: String, version: Int) async {
        guard await root.mutate(.post, "/api/employees/\(API.q(id))/history/\(version)/restore", failed: L.text("恢复历史版本失败"),
                           then: root.loadSetup) != nil else { return }
        if employeeHistory.of == id {
            employeeHistory.shown = false
            await openEmployeeVersion(id, nil)
        }
        edits[id]?.settle(root.employee(id)?.json)
        root.show(L.text("已恢复到第 \(version) 版"))
    }

    /// Give a digital employee the picture chosen: a default face, or an image file, which the
    /// service crops square.
    package func setAvatar(_ employee: String, image: Data) async throws {
        _ = try await api.put("/api/employees/\(API.q(employee))/avatar", ["data": JSON(image.base64EncodedString())])
        await root.loadSetup()
    }

    /// Read the default faces, once: they come with the app.
    func loadFaces() async {
        guard faces.isEmpty, let hashes = try? await api.get("/api/faces")["faces"].array.map(\.str) else { return }
        let api = api
        let read = await withTaskGroup(of: (Int, Data?).self) { group in
            for (n, hash) in hashes.enumerated() { group.addTask { (n, try? await api.data("/api/faces/\(API.q(hash))")) } }
            return await group.reduce(into: [Int: Data]()) { $0[$1.0] = $1.1 }
        }
        // One that did not come through is asked for again with the rest next time.
        guard read.count == hashes.count else { return }
        faces = hashes.indices.compactMap { n in read[n].flatMap { data in NSImage(data: data).map { Face(id: hashes[n], data: data, image: $0) } } }
    }

    /// A default face to choose.
    struct Face: Identifiable {
        let id: String, data: Data, image: NSImage
    }

    /// Take (`adopt`) or decline the newer default text of a field the person edited on a default
    /// digital employee: taken, it takes the place of what is typed there too.
    func seedChoice(_ edit: EmployeeEdit, _ field: String, adopt: Bool) async {
        guard await root.mutate(.post, "/api/employees/\(API.q(edit.id))/seed", ["field": JSON(field), "adopt": JSON(adopt)], then: root.loadSetup) != nil else { return }
        if adopt { edit.draft[field] = edit.original[field] }
        if let now = root.employee(edit.id) { edit.follow(now.json) }
        root.show(adopt ? L.text("已采用新版") : L.text("已保留你的版本"))
    }

    // MARK: Usage

    /// Fetch the model prices again (`POST /api/prices/sync`).
    func syncPrices() async throws {
        _ = try await api.post("/api/prices/sync", [:])
    }

    /// The usage over `period`, as the service writes it.
    func usageSummary(_ period: UsagePeriod) async throws -> UsageSummary {
        UsageSummary(try await api.get("/api/usage?period=\(period.rawValue)"))
    }
}

/// 招聘顾问's suggestions as the global stream changes them, once the page showed them.
extension AgentsStore: StreamListener {
    package func heard(_ notices: [StreamNotice]) async {
        if notices.contains(.employees), tidy.exists { await loadTidy() }
    }

    package func readAll() async {
        if tidy.exists { await loadTidy() }
    }
}
