import Foundation

/// The assistant's pages, in the order of the toolbar's segments: the conversation (with what
/// waits for approval and the follow-ups at its head), the briefs to look back at, its context
/// (`AssistantContext`), and how it works with the teams. Its name, model, privacy and WeChat are
/// in its settings sheet (`AssistantSettingsTab`).
enum AssistantPage: String, CaseIterable, Identifiable {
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
/// that (shown as 另一个我), and what it did.
enum AssistantContext: String, CaseIterable, Identifiable {
    case sources, wiki, log
    var id: String { rawValue }

    var title: String {
        switch self {
        case .sources: L.text("信息源")
        case .wiki: L.text("另一个我")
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

/// The tabs of the assistant's settings sheet: what the person set that is not about its sources,
/// briefs or teams (those are on their pages).
enum AssistantSettingsTab: String, CaseIterable, Identifiable {
    case model, weixin
    var id: String { rawValue }

    var title: String {
        switch self {
        case .model: L.text("模型与隐私")
        case .weixin: L.text("微信")
        }
    }
}

/// The personal assistant (`/api/assistant`): everything its page shows comes in one view the
/// server writes in the app's language; the app reads it when the page first shows, and again
/// when the global stream says the assistant changed. Every action is one request, after which
/// the stream brings the new view.
// @project-doc docs/interfaces/20261031-http_api.md#assistant
extension AppStore {
    func loadAssistant() async {
        let brief = assistantBrief.map { "?brief=\(API.q($0))" } ?? ""
        if let r = try? await api.get("/api/assistant\(brief)"), assistant != r { assistant = r }
        if assistantWikiName != nil { await loadWikiPage() }
    }

    /// One request of the assistant's; a refusal shows as a toast. The view is read again at once,
    /// rather than wait for the stream.
    @discardableResult
    func assistantDo(_ method: String, _ path: String, _ body: JSON = [:], timeout: TimeInterval? = nil, failed: String) async -> JSON? {
        do {
            let r: JSON
            switch method {
            case "PUT": r = try await api.put("/api/assistant\(path)", body)
            case "DELETE": try await api.delete("/api/assistant\(path)"); r = [:]
            default: r = try await api.post("/api/assistant\(path)", body, timeout: timeout)
            }
            await loadAssistant()
            return r
        } catch {
            show(L.text("\(failed)：\(error.localizedDescription)"))
            await loadAssistant()
            return nil
        }
    }

    /// A wake lasts up to five minutes on the server; the request waits for it.
    private static let wakeTimeout: TimeInterval = 330

    @discardableResult
    func saveAssistantSettings(_ body: JSON) async -> Bool {
        await assistantDo("PUT", "/settings", body, failed: L.text("保存失败")) != nil
    }

    /// The assistant's name, as the server says it (the person's, or Janus); 助理 until it is read.
    var assistantName: String { assistant?["name"].string ?? L.text("助理") }

    /// What the person calls the assistant; empty for the default. Whether the server took it.
    @discardableResult
    func setAssistantName(_ name: String) async -> Bool {
        await saveAssistantSettings(["name": JSON(name)])
    }

    /// The daily brief's time (`HH:MM`, or empty for none), and where else it goes (`to`, each
    /// `briefTo` row's field and choice). Whether the server took it.
    @discardableResult
    func setAssistantBrief(at: String, to: [String: Bool] = [:]) async -> Bool {
        var body: JSON = ["briefAt": JSON(at)]
        for (field, on) in to { body[field] = JSON(on) }
        return await saveAssistantSettings(body)
    }

    /// Every how many minutes it looks over what came in, one of the view's `organizeChoices`.
    @discardableResult
    func setAssistantOrganize(minutes: Int) async -> Bool {
        await saveAssistantSettings(["organizeMinutes": JSON(minutes)])
    }

    /// Try the model; what came back is shown beside the button, not as a toast: the answer and
    /// how long it took, or why it failed (`assistantTest`); `assistantTesting` while it runs.
    func testAssistant() async {
        assistantTesting = Date()
        assistantTest = nil
        do {
            let r = try await api.post("/api/assistant/test", [:], timeout: Self.wakeTimeout)
            assistantTest = ["ok": true, "text": JSON(L.text("模型回了「\(r["reply"].str)」· \(r["took"].str)"))]
        } catch {
            assistantTest = ["ok": false, "text": JSON(L.text("没连上：\(error.localizedDescription)"))]
        }
        assistantTesting = nil
        await loadAssistant()
    }

    func assistantConsent(_ agree: Bool) async {
        if !agree, !confirm(L.text("撤回同意？"), L.text("助理会停下，不再收集和唤醒；已经收进来的内容留着，要删就在这里「全部删除」。"), ok: L.text("撤回")) { return }
        await assistantDo("POST", "/consent", ["agree": JSON(agree)], failed: L.text("没存上"))
    }

    func collectAssistant() async {
        if let r = await assistantDo("POST", "/collect", timeout: 120, failed: L.text("收集失败")) {
            show(r["note"].str)
        }
    }

    func assistantBrief() async {
        await assistantDo("POST", "/brief", timeout: Self.wakeTimeout, failed: L.text("简报没写成"))
    }

    /// Say `text` to the assistant with `images`; whether it answered.
    func askAssistant(_ text: String, images: [PastedImage] = []) async -> Bool {
        let body: JSON = ["text": JSON(text), "images": .array(images.map(\.json))]
        return await assistantDo("POST", "/messages", body, timeout: Self.wakeTimeout, failed: L.text("助理没回上")) != nil
    }

    func addAssistantSource(_ body: JSON) async {
        await assistantDo("POST", "/sources", body, failed: L.text("没加上"))
    }

    func updateAssistantSource(_ id: String, _ body: JSON) async {
        await assistantDo("PUT", "/sources/\(API.q(id))", body, failed: L.text("没改成"))
    }

    /// Put an app of a notifications source in a tier (`off`, `collect`, `judge`):
    /// only that app changes.
    func setNotificationTier(_ source: JSON, _ app: String, _ tier: String) async {
        await updateAssistantSource(source["id"].str, ["app": ["app": JSON(app), "tier": JSON(tier)]])
    }

    /// Proactive judging on or off. Off, what waits to be judged is dropped.
    func setAssistantProactive(_ on: Bool) async {
        await saveAssistantSettings(["proactive": JSON(on)])
    }

    /// The quiet hours, `HH:MM` each. Whether the server took them.
    @discardableResult
    func setAssistantQuiet(from: String, to: String) async -> Bool {
        await saveAssistantSettings(["quietFrom": JSON(from), "quietTo": JSON(to)])
    }

    /// The person is writing to the assistant: no judgment starts for the next 30 seconds.
    func assistantTyping() async {
        _ = try? await api.post("/api/assistant/typing", [:])
    }

    func removeAssistantSource(_ s: JSON) async {
        guard confirm(L.text("移除「\(s["name"].str)」？"), L.text("从它收进来的内容一起删掉，原来的文件不受影响。"), ok: L.text("移除")) else { return }
        await assistantDo("DELETE", "/sources/\(API.q(s["id"].str))", failed: L.text("没移除"))
    }

    /// Start connecting WeChat: the server fetches a code to scan, and the stream brings each step.
    func connectWeixin() async {
        await assistantDo("POST", "/weixin/connect", failed: L.text("没开始连接"))
    }

    /// The number WeChat shows on the phone, when the server asks for it.
    func weixinPin(_ code: String) async {
        await assistantDo("POST", "/weixin/pin", ["code": JSON(code)], failed: L.text("没提交上"))
    }

    func cancelWeixin() async {
        await assistantDo("POST", "/weixin/cancel", failed: L.text("没取消"))
    }

    /// Disconnect WeChat, once the person confirmed (the button asks first).
    func disconnectWeixin() async {
        await assistantDo("DELETE", "/weixin", failed: L.text("没断开"))
    }

    /// Read again which apps Notification Center has notifications of, most first, or why it
    /// can't be read (no Full Disk Access).
    func loadNotificationApps(_ source: String) async {
        let r: JSON
        do {
            r = ["apps": .array(try await api.get("/api/assistant/sources/\(API.q(source))/apps")["apps"].array)]
        } catch {
            r = ["error": JSON(error.localizedDescription)]
        }
        if notificationApps[source] != r { notificationApps[source] = r }
    }

    /// Approve the changes of a proposal at `changes` (their `index`).
    func approveProposal(_ id: String, changes: [Int]) async {
        guard let r = await assistantDo("POST", "/proposals/\(API.q(id))/approve", ["changes": JSON.array(changes.map { JSON($0) })], failed: L.text("没整理成")) else { return }
        if let e = r["error"].string { show(L.text("做了 \(r["done"].int ?? 0) 项，后面的停下了：\(e)")) } else { show(L.text("整理好了：\(r["done"].int ?? 0) 项，可以在「操作记录」里撤销")) }
    }

    /// What the assistant may do with the team of workspace `id`: `off`, `ask` or `auto`.
    func setAssistantTeam(_ id: String, access: String) async {
        await saveAssistantSettings(["teams": [id: JSON(access)]])
    }

    /// Send a goal the assistant drafted, with the goal as the person edited it (none: as written).
    func sendAssistantDraft(_ id: String, goal: String? = nil) async {
        let body: JSON = goal.map { ["goal": JSON($0)] } ?? [:]
        if await assistantDo("POST", "/drafts/\(API.q(id))/send", body, failed: L.text("没派出")) != nil {
            show(L.text("已派出"))
        }
    }

    func declineAssistantDraft(_ id: String) async {
        await assistantDo("POST", "/drafts/\(API.q(id))/decline", failed: L.text("没存上"))
    }

    func dismissProposal(_ id: String) async {
        await assistantDo("POST", "/proposals/\(API.q(id))/dismiss", failed: L.text("没存上"))
    }

    func undoAssistant(_ id: String) async {
        guard let r = await assistantDo("POST", "/log/\(API.q(id))/undo", failed: L.text("没撤销成")) else { return }
        let left = r["left"].array.map(\.str)
        show(left.isEmpty ? L.text("已撤销") : L.text("撤销了，这些没能移回：\(left.joined(separator: L.text("、")))"))
    }

    /// Delete a brief; the page goes on with the latest. The button asks first.
    func dropAssistantBrief(_ id: String) async {
        if assistantBrief == id { assistantBrief = nil }
        await assistantDo("DELETE", "/briefs/\(API.q(id))", failed: L.text("没删掉"))
    }

    /// Clear the conversation; what the assistant kept from it stays. The button asks first.
    func clearAssistantMessages() async {
        await assistantDo("DELETE", "/messages", failed: L.text("没清空"))
    }

    /// Show brief `id` (none: the latest) on the briefs page.
    func showAssistantBrief(_ id: String?) async {
        assistantBrief = id
        await loadAssistant()
    }

    /// Tick a follow-up off, or bring it back.
    func tickFollowUp(_ id: String, done: Bool) async {
        await assistantDo("PUT", "/follow-ups/\(API.q(id))", ["done": JSON(done)], failed: L.text("没存上"))
    }

    func dropFollowUp(_ id: String) async {
        await assistantDo("DELETE", "/follow-ups/\(API.q(id))", failed: L.text("没删掉"))
    }

    /// Open the goal of follow-up `row` (a row of `today.followUps` or `brief.send`) to read and
    /// edit before it goes to team `team` (`{id, name}`).
    func prepareFollowUpSend(_ row: JSON, team: JSON) {
        assistantSend = FollowUpSend(id: row["id"].str, team: team["id"].str, teamName: team["name"].str, goal: row["goal"].str)
    }

    /// Send the follow-up opened by `prepareFollowUpSend` with its goal as it stands; it closes
    /// once the server took it.
    func confirmFollowUpSend() async {
        guard let s = assistantSend else { return }
        let body: JSON = ["workspace": JSON(s.team), "goal": JSON(s.goal)]
        if await assistantDo("POST", "/follow-ups/\(API.q(s.id))/send", body, failed: L.text("没派出")) != nil {
            if assistantSend?.id == s.id { assistantSend = nil }
            show(L.text("已派出"))
        }
    }

    /// Show page `name` of the wiki on the context page.
    func openWikiPage(_ name: String) async {
        if assistantWikiName != name { assistantWikiPage = nil }
        assistantWikiName = name
        assistantContext = .wiki
        assistantPage = .context
        await loadWikiPage()
    }

    /// Read the open page again (`GET /api/assistant/wiki/page`); gone (deleted, here or in
    /// another editor), nothing is open.
    func loadWikiPage() async {
        guard let name = assistantWikiName else { return }
        do {
            let r = try await api.get("/api/assistant/wiki/page?name=\(API.q(name))")
            if assistantWikiName == name, assistantWikiPage != r { assistantWikiPage = r }
        } catch {
            if assistantWikiName == name {
                assistantWikiName = nil
                assistantWikiPage = nil
            }
        }
    }

    /// Save the whole Markdown of page `name` as the person edited it. Whether the server took it.
    func saveWikiPage(_ name: String, text: String) async -> Bool {
        await assistantDo("PUT", "/wiki/page", ["name": JSON(name), "text": JSON(text)], failed: L.text("没存上")) != nil
    }

    /// Start a page of kind `kind` (one of the view's `wiki.kinds`), and open it. Whether the server took it.
    func createWikiPage(_ name: String, kind: String) async -> Bool {
        guard let r = await assistantDo("PUT", "/wiki/page", ["name": JSON(name), "kind": JSON(kind)], failed: L.text("没建成")) else { return false }
        await openWikiPage(r["name"].string ?? name)
        return true
    }

    /// Delete page `name`, once the person confirmed (the page asks first).
    func deleteWikiPage(_ name: String) async {
        if await assistantDo("DELETE", "/wiki/page?name=\(API.q(name))", failed: L.text("没删掉")) != nil, assistantWikiName == name {
            assistantWikiName = nil
            assistantWikiPage = nil
        }
    }

    /// Undo the change `commit` made to page `name`.
    func restoreWikiPage(_ name: String, commit: String) async {
        if await assistantDo("POST", "/wiki/page/restore", ["name": JSON(name), "commit": JSON(commit)], failed: L.text("没撤销成")) != nil {
            show(L.text("已撤销"))
        }
    }

    /// Take a suggestion of the assistant's on what the person wrote (`accept`), or let it go.
    func answerSuggestion(_ id: String, accept: Bool) async {
        await assistantDo("POST", "/suggestions/\(API.q(id))/\(accept ? "accept" : "dismiss")", failed: L.text("没存上"))
    }

    /// Show a part of the context page.
    func showAssistantContext(_ part: AssistantContext) {
        assistantContext = part
        assistantPage = .context
    }

    func forgetAssistant() async {
        guard confirm(L.text("删除助理的全部数据？"), L.text("模型设置、密钥、信息源、收进来的内容、个人 Wiki、跟进、对话和日志都删掉，删了就找不回来。原来的文件不受影响。"), ok: L.text("全部删除")) else { return }
        await assistantDo("DELETE", "", failed: L.text("没删掉"))
        assistantSettingsOpen = false
        assistantPage = .home
        assistantContext = .sources
        assistantBrief = nil
        assistantWikiName = nil
        assistantWikiPage = nil
        assistantSend = nil
    }
}

/// A follow-up opened to send to a team: which, to whom, and the goal as the person edits it.
struct FollowUpSend: Equatable {
    let id: String
    let team: String
    let teamName: String
    var goal: String
}
