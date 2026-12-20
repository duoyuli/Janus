import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// The teams in the sidebar and on their pages: each team's run records, the teams runs were made
/// in (deleted ones too), which have something at work, and a goal handed to a team's lead.
@Observable @MainActor
package final class TeamsStore {
    let root: AppStore
    let api: API

    /// Each team's run records, newest first, read a page at a time once its page has shown
    /// (`loadHistory`); refreshed with the other lists.
    package private(set) var histories: [String: RecordPager] = [:]
    /// Every team goal runs were made in, as their snapshots name it (`GET /api/runs/teams`).
    var runTeams: [JSON] = []
    /// Teams deleted since, whose runs stay (`deleted` as the server marks them): listed after
    /// the others, so their runs are found.
    var pastTeams: [JSON] { runTeams.filter { $0["deleted"].bool == true } }
    /// The teams with something at work now (`working` of `GET /api/runs/teams`).
    var workingTeams: Set<String> = []
    package var goalDraft = ""
    /// Images pasted into the goal, sent with it.
    package var goalImages: [PastedImage] = []
    /// A goal being handed to the lead, from the check before it to the run created: 交给负责人
    /// waits for it, so a second click or ⌘↩ does not start the same goal twice.
    var startingRun = false

    init(root: AppStore) {
        self.root = root
        api = root.api
    }

    /// Read a team's run records the first time its page shows; later reads come with the other lists (`listsRead`).
    func loadHistory(_ team: String) async {
        guard histories[team] == nil else { return }
        let pager = RecordPager(list: "/api/runs?team=\(team.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? "")", api: api)
        histories[team] = pager
        await pager.refresh()
    }

    /// The teams runs were made in, and which are at work.
    func loadRunTeams() async {
        do {
            let r = try await api.get("/api/runs/teams")
            if r["teams"].array != runTeams { runTeams = r["teams"].array }
            let working = Set(r["working"].strings)
            if working != workingTeams { workingTeams = working }
        } catch {
            if !Task.isCancelled { root.fail(error, context: L.text("读取任务列表失败"), retry: { [weak self] in await self?.root.loadRuns() }) }
        }
    }

    /// What the service makes of folder `path` for a team (`GET /api/teams/inspect`); nil when it
    /// cannot say.
    func inspectFolder(_ path: String) async -> JSON? {
        try? await api.get("/api/teams/inspect?path=\(API.q(path))")
    }

    func createRun(goal: String, team: String, images: [PastedImage] = []) async {
        guard !startingRun else { return }
        startingRun = true
        defer { startingRun = false }
        do {
            // What the person should know before it starts (changes not committed yet, which the
            // run can start from too; another run in a directory outside git); they may go ahead.
            let pre = try await api.get("/api/runs/preflight?team=\(team.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? team)")
            let warnings = pre["warnings"].strings
            var carry = false
            if !pre["uncommitted"].strings.isEmpty {
                guard let picked = choose(L.text("带上还没提交的改动吗？"), warnings.joined(separator: "\n\n"),
                                          [L.text("带上这些改动"), L.text("不带，从最近的提交开始")]) else { return }
                carry = picked == 0
            } else if !warnings.isEmpty, !confirm(L.text("继续执行？"), warnings.joined(separator: "\n\n"), ok: L.text("继续"), destructive: false) {
                return
            }
            let r = try await api.post("/api/runs", ["goal": JSON(goal), "team": JSON(team), "images": .array(images.map(\.json)), "carry": .bool(carry)], timeout: images.isEmpty ? nil : 120)
            goalDraft = ""
            goalImages = []
            await root.loadRuns()
            root.open(.run(r["id"].str))
        } catch { root.fail(error, context: L.text("创建失败")) }
    }
}

/// What the teams show comes with the record lists: read again whenever the root reads those.
extension TeamsStore: StreamListener {
    /// No notice of its own: every one that changes a team's records makes the root read the lists.
    package func heard(_ notice: StreamNotice) async {}

    /// Reading all reads the lists again, which reads these.
    package func readAll() async {}

    package func listsRead() async {
        for pager in histories.values { await pager.refresh() }
        await loadRunTeams()
    }
}
