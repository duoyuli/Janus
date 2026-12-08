import Foundation

/// What the steward's pages have open: kept by the store so a page keeps it while the person looks
/// elsewhere (and a test can open it). Only the pages' own state; nothing the server knows.
@Observable @MainActor
final class StewardPanels {
    /// The source cards on the context page opened to their settings, by source id.
    var sourcesOpen: Set<String> = []
    /// The session folders just added, shown a moment where they went.
    var freshFolders: Set<String> = []
    /// The connector cards showing what they left aside today, by source id.
    var skippedOpen: Set<String> = []
    /// The panel of when the daily brief is written, on the briefs page, is open.
    var scheduleOpen = false
}

/// The steward's pages, in the order of the toolbar's segments: the conversation (with what
/// waits for approval and the follow-ups at its head), the briefs to look back at, its context
/// (`StewardContext`), and how it works with the teams. Its name, model, WeChat
/// and privacy are Settings › 管家 (`StewardSettingsView`); the rest is set on the page it belongs to.
enum StewardPage: String, CaseIterable, Identifiable {
    case home, briefs, context, teams
    var id: String { rawValue }

    var title: String {
        switch self {
        case .home: L.text("对话")
        case .briefs: L.text("简报")
        case .context: L.text("上下文")
        case .teams: L.text("与团队协作")
        }
    }
}

/// The parts of the context page, in the order things flow: what it reads, the wiki it writes from
/// that (shown as Wiki), and what it did.
enum StewardContext: String, CaseIterable, Identifiable {
    case sources, log, wiki
    var id: String { rawValue }

    var title: String {
        switch self {
        case .sources: L.text("信息源")
        case .wiki: "Wiki"
        case .log: L.text("操作记录")
        }
    }

    var symbol: String {
        switch self {
        case .sources: "tray.and.arrow.down"
        case .wiki: "book.closed"
        case .log: "checklist"
        }
    }
}

/// The steward (`/api/steward`): everything its page shows comes in one view the
/// server writes in the app's language; the app reads it when the page first shows, and again
/// when the global stream says the steward changed. Every action is one request, after which
/// the stream brings the new view.
// @project-doc docs/interfaces/20261206-http_api_steward.md#steward
extension AppStore {
    func loadSteward() async {
        let brief = stewardBrief.map { "?brief=\(API.q($0))" } ?? ""
        if let r = try? await api.get("/api/steward\(brief)"), steward != r { steward = r }
        if stewardWikiName != nil { await loadWikiPage() }
        if stewardConnect?.flowId != nil { await reloadConnect() }
    }

    /// One request of the steward's; a refusal shows as a toast. The view is read again at once,
    /// rather than wait for the stream.
    @discardableResult
    func stewardDo(_ method: String, _ path: String, _ body: JSON = [:], timeout: TimeInterval? = nil, failed: String) async -> JSON? {
        do {
            let r: JSON
            switch method {
            case "PUT": r = try await api.put("/api/steward\(path)", body)
            case "DELETE": try await api.delete("/api/steward\(path)"); r = [:]
            default: r = try await api.post("/api/steward\(path)", body, timeout: timeout)
            }
            await loadSteward()
            return r
        } catch {
            show(L.text("\(failed)：\(error.localizedDescription)"))
            await loadSteward()
            return nil
        }
    }

    /// A wake lasts up to five minutes on the server; the request waits for it.
    private static let wakeTimeout: TimeInterval = 330

    @discardableResult
    func saveStewardSettings(_ body: JSON) async -> Bool {
        await stewardDo("PUT", "/settings", body, failed: L.text("保存失败")) != nil
    }

    /// The steward's name, as the server says it (the person's, or Janus); 管家 until it is read.
    var stewardName: String { steward?["name"].string ?? L.text("管家") }

    /// What the person calls the steward; empty for the default. Whether the server took it.
    @discardableResult
    func setStewardName(_ name: String) async -> Bool {
        await saveStewardSettings(["name": JSON(name)])
    }

    /// The daily brief's time (`HH:MM`, or empty for none), and where else it goes (`to`, each
    /// `briefTo` row's field and choice). Whether the server took it.
    @discardableResult
    func setStewardBrief(at: String, to: [String: Bool] = [:]) async -> Bool {
        var body: JSON = ["briefAt": JSON(at)]
        for (field, on) in to { body[field] = JSON(on) }
        return await saveStewardSettings(body)
    }

    /// Every how many minutes it looks over what came in, one of the view's `organizeChoices`.
    @discardableResult
    func setStewardOrganize(minutes: Int) async -> Bool {
        await saveStewardSettings(["organizeMinutes": JSON(minutes)])
    }

    /// Look over what came in now, not at the next interval: the server starts it and the page
    /// follows it through the steward's events.
    func organizeStewardNow() async {
        await stewardDo("POST", "/organize", failed: L.text("没开始整理"))
    }

    /// Inspect the wiki now, not tonight; it goes on its own, followed like a look.
    func inspectStewardNow() async {
        await stewardDo("POST", "/inspect", failed: L.text("没开始巡检"))
    }

    /// Try the model; what came back is shown beside the button, not as a toast: the answer and
    /// how long it took, or why it failed (`stewardTest`); `stewardTesting` while it runs.
    func testSteward() async {
        stewardTesting = Date()
        stewardTest = nil
        do {
            let r = try await api.post("/api/steward/test", [:], timeout: Self.wakeTimeout)
            stewardTest = ["ok": true, "text": JSON(L.text("模型回了「\(r["reply"].str)」· \(r["took"].str)"))]
        } catch {
            stewardTest = ["ok": false, "text": JSON(L.text("没连上：\(error.localizedDescription)"))]
        }
        stewardTesting = nil
        await loadSteward()
    }

    func stewardConsent(_ agree: Bool) async {
        if !agree, !confirm(L.text("撤回同意？"), L.text("管家会停下，不再收集和唤醒；已经收进来的内容留着，要删就在这里「全部删除」。"), ok: L.text("撤回")) { return }
        await stewardDo("POST", "/consent", ["agree": JSON(agree)], failed: L.text("没存上"))
    }

    func collectSteward() async {
        if let r = await stewardDo("POST", "/collect", timeout: 120, failed: L.text("收集失败")) {
            show(r["note"].str)
        }
    }

    func stewardBrief() async {
        await stewardDo("POST", "/brief", timeout: Self.wakeTimeout, failed: L.text("简报没写成"))
    }

    /// Say `text` to the steward with `images`; whether it answered.
    func askSteward(_ text: String, images: [PastedImage] = []) async -> Bool {
        let body: JSON = ["text": JSON(text), "images": .array(images.map(\.json))]
        return await stewardDo("POST", "/messages", body, timeout: Self.wakeTimeout, failed: L.text("管家没回上")) != nil
    }

    func addStewardSource(_ body: JSON) async {
        await stewardDo("POST", "/sources", body, failed: L.text("没加上"))
    }

    func updateStewardSource(_ id: String, _ body: JSON) async {
        await stewardDo("PUT", "/sources/\(API.q(id))", body, failed: L.text("没改成"))
    }

    /// Add a folder of agent sessions to `source`, its agent left to the server; the card opens
    /// with the folders the server made of it marked a moment.
    func addSessionFolder(_ source: JSON, _ path: String) async {
        let id = source["id"].str
        let records = source["records"].array
        let before = Set(records.map { $0["path"].str })
        let all: [JSON] = records.map { ["of": $0["of"], "path": $0["path"]] } + [["path": JSON(path)]]
        await updateStewardSource(id, ["records": JSON.array(all)])
        let now = steward?["sources"].array.first { $0["id"].str == id }?["records"].array ?? []
        stewardPanels.freshFolders = Set(now.map { $0["path"].str }).subtracting(before)
        stewardPanels.sourcesOpen.insert(id)
        try? await Task.sleep(for: .seconds(4))
        stewardPanels.freshFolders = []
    }

    /// Put an app of a notifications source in a tier (`off`, `collect`, `judge`):
    /// only that app changes.
    func setNotificationTier(_ source: JSON, _ app: String, _ tier: String) async {
        await updateStewardSource(source["id"].str, ["app": ["app": JSON(app), "tier": JSON(tier)]])
    }

    /// Proactive judging on or off. Off, what waits to be judged is dropped.
    func setStewardProactive(_ on: Bool) async {
        await saveStewardSettings(["proactive": JSON(on)])
    }

    /// The quiet hours, `HH:MM` each. Whether the server took them.
    @discardableResult
    func setStewardQuiet(from: String, to: String) async -> Bool {
        await saveStewardSettings(["quietFrom": JSON(from), "quietTo": JSON(to)])
    }

    /// The person is writing to the steward: no judgment starts for the next 30 seconds.
    func stewardTyping() async {
        _ = try? await api.post("/api/steward/typing", [:])
    }

    func removeStewardSource(_ s: JSON) async {
        let detail = s["connector"].isNull
            ? L.text("从它收进来的内容一起删掉，原来的文件不受影响。")
            : L.text("从它收进来的内容和它的登录一起删掉。") + " " + s["connector"]["revoke"].str
        guard confirm(L.text("移除「\(s["name"].str)」？"), detail, ok: L.text("移除")) else { return }
        await stewardDo("DELETE", "/sources/\(API.q(s["id"].str))", failed: L.text("没移除"))
    }

    /// Start connecting WeChat: the server fetches a code to scan, and the stream brings each step.
    func connectWeixin() async {
        await stewardDo("POST", "/weixin/connect", failed: L.text("没开始连接"))
    }

    /// The number WeChat shows on the phone, when the server asks for it.
    func weixinPin(_ code: String) async {
        await stewardDo("POST", "/weixin/pin", ["code": JSON(code)], failed: L.text("没提交上"))
    }

    func cancelWeixin() async {
        await stewardDo("POST", "/weixin/cancel", failed: L.text("没取消"))
    }

    /// Disconnect WeChat, once the person confirmed (the button asks first).
    func disconnectWeixin() async {
        await stewardDo("DELETE", "/weixin", failed: L.text("没断开"))
    }

    /// Read again which apps Notification Center has notifications of, most first, or why it
    /// can't be read (no Full Disk Access).
    func loadNotificationApps(_ source: String) async {
        let r: JSON
        do {
            r = ["apps": .array(try await api.get("/api/steward/sources/\(API.q(source))/apps")["apps"].array)]
        } catch {
            r = ["error": JSON(error.localizedDescription)]
        }
        if notificationApps[source] != r { notificationApps[source] = r }
    }

    /// What the steward may do with the team of workspace `id`: `off`, `ask` or `auto`.
    func setStewardTeam(_ id: String, access: String) async {
        await saveStewardSettings(["teams": [id: JSON(access)]])
    }

    /// Send a goal the steward drafted, with the goal as the person edited it (none: as written).
    func sendStewardDraft(_ id: String, goal: String? = nil) async {
        let body: JSON = goal.map { ["goal": JSON($0)] } ?? [:]
        if await stewardDo("POST", "/drafts/\(API.q(id))/send", body, failed: L.text("没派出")) != nil {
            show(L.text("已派出"))
        }
    }

    func declineStewardDraft(_ id: String) async {
        await stewardDo("POST", "/drafts/\(API.q(id))/decline", failed: L.text("没存上"))
    }

    /// Undo one thing the steward did; what could not come back (a tidied file the Trash keeps)
    /// says so in the toast.
    func undoSteward(_ id: String) async {
        guard let r = await stewardDo("POST", "/log/\(API.q(id))/undo", failed: L.text("没撤销成")) else { return }
        let left = r["left"].array.map(\.str)
        show(left.isEmpty ? L.text("已撤销") : L.text("已撤销，有几项没能放回：\(left.joined(separator: "；"))"))
    }

    /// Look at a folder now for a tidying plan, not at its next turn; it goes on its own.
    func tidyStewardNow(_ source: String) async {
        await stewardDo("POST", "/sources/\(API.q(source))/tidy", failed: L.text("没开始看"))
    }

    /// Run a waiting plan but for the changes at `skip`; the toast says what was done and what
    /// was skipped and why.
    func runStewardPlan(_ id: String, skip: [Int]) async {
        guard let r = await stewardDo("POST", "/plans/\(API.q(id))/run", ["skip": .array(skip.map { JSON($0) })], timeout: 120,
                                      failed: L.text("没整理成")) else { return }
        let skipped = r["skipped"].array.map(\.str)
        show(skipped.isEmpty ? r["line"].str : "\(r["line"].str)：\(skipped.joined(separator: "；"))")
    }

    /// Set a waiting plan aside, nothing done.
    func dismissStewardPlan(_ id: String) async {
        await stewardDo("POST", "/plans/\(API.q(id))/dismiss", failed: L.text("没存上"))
    }

    /// Delete a brief; the page goes on with the latest. The button asks first.
    func dropStewardBrief(_ id: String) async {
        if stewardBrief == id { stewardBrief = nil }
        await stewardDo("DELETE", "/briefs/\(API.q(id))", failed: L.text("没删掉"))
    }

    /// Clear the conversation; what the steward kept from it stays. The button asks first.
    func clearStewardMessages() async {
        await stewardDo("DELETE", "/messages", failed: L.text("没清空"))
    }

    /// Show brief `id` (none: the latest) on the briefs page.
    func showStewardBrief(_ id: String?) async {
        stewardBrief = id
        await loadSteward()
    }

    /// Tick a follow-up off, or bring it back.
    func tickFollowUp(_ id: String, done: Bool) async {
        await stewardDo("PUT", "/follow-ups/\(API.q(id))", ["done": JSON(done)], failed: L.text("没存上"))
    }

    func dropFollowUp(_ id: String) async {
        await stewardDo("DELETE", "/follow-ups/\(API.q(id))", failed: L.text("没删掉"))
    }

    /// Open the goal of follow-up `row` (a row of `today.followUps` or `brief.send`) to read and
    /// edit before it goes to team `team` (`{id, name}`).
    func prepareFollowUpSend(_ row: JSON, team: JSON) {
        stewardSend = FollowUpSend(id: row["id"].str, team: team["id"].str, teamName: team["name"].str, goal: row["goal"].str)
    }

    /// Send the follow-up opened by `prepareFollowUpSend` with its goal as it stands; it closes
    /// once the server took it.
    func confirmFollowUpSend() async {
        guard let s = stewardSend else { return }
        let body: JSON = ["workspace": JSON(s.team), "goal": JSON(s.goal)]
        if await stewardDo("POST", "/follow-ups/\(API.q(s.id))/send", body, failed: L.text("没派出")) != nil {
            if stewardSend?.id == s.id { stewardSend = nil }
            show(L.text("已派出"))
        }
    }

    /// Show page `name` of the wiki on the context page.
    func openWikiPage(_ name: String) async {
        if stewardWikiName != name { stewardWikiPage = nil }
        stewardWikiName = name
        stewardContext = .wiki
        stewardPage = .context
        await loadWikiPage()
    }

    /// Read the open page again (`GET /api/steward/wiki/page`); gone (deleted, here or in
    /// another editor), nothing is open.
    func loadWikiPage() async {
        guard let name = stewardWikiName else { return }
        do {
            let r = try await api.get("/api/steward/wiki/page?name=\(API.q(name))")
            if stewardWikiName == name, stewardWikiPage != r { stewardWikiPage = r }
        } catch {
            if stewardWikiName == name {
                stewardWikiName = nil
                stewardWikiPage = nil
            }
        }
    }

    /// Save the whole Markdown of page `name` as the person edited it from `base`. Whether the
    /// server took it.
    func saveWikiPage(_ name: String, text: String, base: String) async -> Bool {
        await stewardDo("PUT", "/wiki/page", ["name": JSON(name), "text": JSON(text), "base": JSON(base)], failed: L.text("没存上")) != nil
    }

    /// Start a page of kind `kind` (one of the view's `wiki.kinds`), and open it. Whether the server took it.
    func createWikiPage(_ name: String, kind: String) async -> Bool {
        guard let r = await stewardDo("PUT", "/wiki/page", ["name": JSON(name), "kind": JSON(kind)], failed: L.text("没建成")) else { return false }
        await openWikiPage(r["name"].string ?? name)
        return true
    }

    /// Delete page `name`, once the person confirmed (the page asks first).
    func deleteWikiPage(_ name: String) async {
        if await stewardDo("DELETE", "/wiki/page?name=\(API.q(name))", failed: L.text("没删掉")) != nil, stewardWikiName == name {
            stewardWikiName = nil
            stewardWikiPage = nil
        }
    }

    /// Undo the change `commit` made to page `name`.
    func restoreWikiPage(_ name: String, commit: String) async {
        if await stewardDo("POST", "/wiki/page/restore", ["name": JSON(name), "commit": JSON(commit)], failed: L.text("没撤销成")) != nil {
            show(L.text("已撤销"))
        }
    }

    /// Test the address typed in the form as the Git repository to keep the wiki in sync with,
    /// and connect it when every line passes: the form then closes; otherwise it shows the lines
    /// of the test as the server words them.
    func testWikiRemote() async {
        guard let url = stewardWikiRemote?.url.trimmingCharacters(in: .whitespaces), !url.isEmpty, stewardWikiRemote?.testing == false else { return }
        stewardWikiRemote?.testing = true
        let r = await stewardDo("POST", "/wiki/remote", ["url": JSON(url)], timeout: 240, failed: L.text("没测成"))
        stewardWikiRemote?.testing = false
        guard let r else { return }
        stewardWikiRemote?.checks = r["checks"].array
        if r["connected"].truthy { stewardWikiRemote = nil }
    }

    /// Stop syncing the wiki, once the person confirmed (the page asks first).
    func disconnectWikiRemote() async {
        await stewardDo("DELETE", "/wiki/remote", failed: L.text("没断开"))
    }

    /// Sync the wiki with its repository now, not at the next interval.
    func syncWikiNow() async {
        await stewardDo("POST", "/wiki/remote/sync", timeout: 150, failed: L.text("没同步成"))
    }

    /// The person's answer to what the sync asks (one of `wiki.remote.ask.choices`).
    func answerWikiRemote(_ choice: String) async {
        await stewardDo("POST", "/wiki/remote/answer", ["choice": JSON(choice)], timeout: 150, failed: L.text("没同步成"))
    }

    /// Take a suggestion of the steward's on what the person wrote (`accept`), or let it go.
    func answerSuggestion(_ id: String, accept: Bool) async {
        await stewardDo("POST", "/suggestions/\(API.q(id))/\(accept ? "accept" : "dismiss")", failed: L.text("没存上"))
    }

    /// Show a part of the context page.
    func showStewardContext(_ part: StewardContext) {
        stewardContext = part
        stewardPage = .context
    }

    func forgetSteward() async {
        guard confirm(L.text("删除管家的全部数据？"), L.text("模型设置、密钥、信息源、收进来的内容、个人 Wiki、跟进、对话和日志都删掉，删了就找不回来。原来的文件和同步 Wiki 的 Git 仓库不受影响。"), ok: L.text("全部删除")) else { return }
        await stewardDo("DELETE", "", failed: L.text("没删掉"))
        stewardPage = .home
        stewardContext = .wiki
        stewardBrief = nil
        stewardWikiName = nil
        stewardWikiPage = nil
        stewardSend = nil
        stewardWikiRemote = nil
    }
}

/// The form connecting the wiki to a Git repository: the address typed, whether its test runs,
/// and the lines of the last test.
struct WikiRemoteForm: Equatable {
    var url = ""
    var testing = false
    var checks: [JSON] = []
}

/// A follow-up opened to send to a team: which, to whom, and the goal as the person edits it.
struct FollowUpSend: Equatable {
    let id: String
    let team: String
    let teamName: String
    var goal: String
}
