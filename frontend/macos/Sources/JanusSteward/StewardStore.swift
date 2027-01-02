import Foundation
import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// The steward (`/api/steward`): everything its page shows comes in one view the
/// server writes in the app's language; the app reads it when the page first shows, and again
/// when the global stream says the steward changed. Every action is one request (`mutate`), after
/// which the view is read again at once rather than wait for the stream.
@Observable @MainActor
package final class StewardStore {
    let root: AppStore
    let api: API

    /// The steward's page as the server writes it (`GET /api/steward`), once it has shown; read
    /// again when the global stream says the steward changed.
    package var read: Loadable<JSON> = .idle
    /// The steward's view as last read; none before one came.
    package var view: JSON? { read.value }
    /// The wiki page open in the panel (its name), and the page as the server last wrote it
    /// (`GET /api/steward/wiki/page`), read again with the steward's view.
    package var stewardWikiName: String?
    package var stewardWikiPage: JSON?
    /// The kinds of wiki pages folded in the list, on this Mac: the journal until opened, a page a day.
    package private(set) var wikiFolded = Set(UserDefaults.janus.stringArray(forKey: "janus.wikiFolded") ?? ["journal"]) {
        didSet { UserDefaults.janus.set(wikiFolded.sorted(), forKey: "janus.wikiFolded") }
    }
    /// What the steward's pages have open.
    package let stewardPanels = StewardPanels()
    /// The briefs and drafts the server was told the person saw.
    @ObservationIgnored private var briefsSeen: Set<String> = []
    /// The brief the panel shows; none for the latest.
    var stewardBrief: String?
    /// The wiki's Git repository being connected, while its form shows.
    package var stewardWikiRemote: WikiRemoteForm?
    /// What the person is writing to the steward, and the pictures pasted with it, kept while
    /// they look at other pages.
    package var stewardDraft = ""
    package var stewardImages: [PastedImage] = []
    /// When the try of the steward's model under way started, and how the last one went
    /// (`ok`, `text`), shown beside the button.
    var stewardTesting: Date?
    package var stewardTest: JSON?
    /// The apps Notification Center has notifications of, by notifications source, as last read
    /// (`GET /api/steward/sources/{id}/apps`): `apps` with what collecting one means, or why they
    /// can't be read (`problem`).
    package var notificationApps: [String: JSON] = [:]
    /// The agent sessions kept that match `stewardPanels.keptWords`, as last read
    /// (`GET /api/steward/sessions`): `rows`, how many to ask for to see more (`next`), and what to
    /// say when there are none (`empty`).
    package var keptSessions: Loadable<JSON> = .idle

    /// What the routine shown on the briefs page wrote (`GET /api/steward/routines/{n}/drafts`), with whose
    /// it is (`of`); read again with the steward's view.
    package internal(set) var routineDrafts: Loadable<JSON> = .idle
    /// Which of its drafts; none for the latest.
    var stewardDraftShown: String?
    /// What was ignored or deleted while the steward's page shows and not taken back, oldest first.
    package private(set) var settledBatches: [SettledBatch] = []

    /// A follow-up opened to pass on: its goal, where it goes and who does it.
    package var stewardSend: FollowUpSend? {
        get { root.sheet { if case .followUpSend(let s) = $0 { s } else { nil } } }
        set { root.setSheet(newValue, AppSheet.followUpSend) { if case .followUpSend(let s) = $0 { s } else { nil } } }
    }
    /// An account being connected to the steward, while its sheet shows.
    package var stewardConnect: StewardConnect? {
        get { root.sheet { if case .connect(let c) = $0 { c } else { nil } } }
        set { root.setSheet(newValue, AppSheet.connect) { if case .connect(let c) = $0 { c } else { nil } } }
    }

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    package func loadSteward() async {
        let brief = stewardBrief.map { "?brief=\(API.q($0))" } ?? "", before = view
        await root.load(self, \.read, "/api/steward\(brief)", context: L.text("读取管家失败")) { $0 }
        // Before anything else is read: what the briefs page shows may just have gone.
        settleBrief(before)
        keepPicks()
        if stewardWikiName != nil { await loadWikiPage() }
        await loadRoutineDrafts()
        if stewardConnect?.flowId != nil { await reloadConnect() }
    }

    /// A wake lasts up to five minutes on the server; the request waits for it.
    private static let wakeTimeout: TimeInterval = 330

    @discardableResult
    func saveStewardSettings(_ body: JSON) async -> Bool {
        await root.mutate(.put, "/api/steward/settings", body, failed: L.text("保存失败"), then: loadSteward) != nil
    }

    /// Whether chats and runs get 「关于你」. Whether the server took it.
    @discardableResult
    package func setStewardAboutYou(_ on: Bool) async -> Bool {
        await saveStewardSettings(["aboutYou": JSON(on)])
    }

    /// How hard the steward's model thinks before it answers (one of the view's `thinkings`).
    /// Whether the server took it.
    @discardableResult
    package func setStewardThinking(_ level: String) async -> Bool {
        await saveStewardSettings(["thinking": JSON(level)])
    }

    /// The steward's name, as the server says it (the person's, or Janus); 管家 until it is read.
    package var stewardName: String { view?["name"].string ?? L.text("管家") }

    /// What the person calls the steward; empty for the default. Whether the server took it.
    @discardableResult
    package func setStewardName(_ name: String) async -> Bool {
        await saveStewardSettings(["name": JSON(name)])
    }

    /// Whether the daily brief is written, its time (`HH:MM`), and where else it goes (`to`, each
    /// `briefTo` row's field and choice), those given. Whether the server took it.
    @discardableResult
    package func setStewardBrief(on: Bool? = nil, at: String? = nil, to: [String: Bool] = [:]) async -> Bool {
        var body: JSON = [:]
        if let on { body["briefOn"] = JSON(on) }
        if let at { body["briefAt"] = JSON(at) }
        for (field, on) in to { body[field] = JSON(on) }
        return await saveStewardSettings(body)
    }

    /// Every how many minutes it looks over what came in, one of the view's `organizeChoices`.
    @discardableResult
    package func setStewardOrganize(minutes: Int) async -> Bool {
        await saveStewardSettings(["organizeMinutes": JSON(minutes)])
    }

    /// The hour each night it reviews the wiki (`HH:00`), one of the view's `revisitChoices`.
    @discardableResult
    package func setStewardRevisit(at: String) async -> Bool {
        await saveStewardSettings(["revisitAt": JSON(at)])
    }

    /// Put `text` into the box, for the person to finish and send.
    package func write(_ text: String) {
        stewardDraft = text
        stewardPanels.write()
    }

    /// Look over what came in now, not at the next interval: the server starts it and the page
    /// follows it through the steward's events.
    func organizeStewardNow() async {
        await root.mutate(.post, "/api/steward/organize", failed: L.text("没开始归纳"), then: loadSteward)
    }

    /// Try the model; what came back is shown beside the button, not as a toast: the answer and
    /// how long it took, or why it failed (`stewardTest`); `stewardTesting` while it runs.
    package func testSteward() async {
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
        await root.mutate(.post, "/api/steward/consent", ["agree": JSON(agree)], failed: L.text("没存上"), then: loadSteward)
    }

    package func collectSteward() async {
        if let r = await root.mutate(.post, "/api/steward/collect", timeout: 120, failed: L.text("收集失败"), then: loadSteward) {
            root.show(r["note"].str)
        }
    }

    func stewardBrief() async {
        await root.mutate(.post, "/api/steward/brief", timeout: Self.wakeTimeout, failed: L.text("简报没写成"), then: loadSteward)
    }

    /// Say `text` to the steward with `images`; whether it is in the conversation. The answer comes there too,
    /// or why there is none.
    func askSteward(_ text: String, images: [PastedImage] = []) async -> Bool {
        let body: JSON = ["text": JSON(text), "images": .array(images.map(\.json))]
        stewardPanels.declined = []
        return await root.mutate(.post, "/api/steward/messages", body, failed: L.text("没发给管家"), then: loadSteward) != nil
    }

    func addStewardSource(_ body: JSON) async {
        await root.mutate(.post, "/api/steward/sources", body, failed: L.text("没加上"), then: loadSteward)
    }

    package func updateStewardSource(_ id: String, _ body: JSON) async {
        await root.mutate(.put, "/api/steward/sources/\(API.q(id))", body, failed: L.text("没改成"), then: loadSteward)
    }

    /// Add a folder of agent sessions to `source`, its agent left to the server; the source opens
    /// with the folders the server made of it marked a moment.
    func addSessionFolder(_ source: JSON, _ path: String) async {
        let id = source["id"].str
        let records = source["records"].array
        let before = Set(records.map { $0["path"].str })
        let all: [JSON] = records.map { ["of": $0["of"], "path": $0["path"]] } + [["path": JSON(path)]]
        await updateStewardSource(id, ["records": JSON.array(all)])
        let now = view?["sources"].array.first { $0["id"].str == id }?["records"].array ?? []
        stewardPanels.markFresh(Set(now.map { $0["path"].str }).subtracting(before))
        stewardPanels.sourcesOpen.insert(id)
    }

    /// Collect an app of a notifications source, or no longer: only that app changes.
    package func collectNotificationApp(_ source: JSON, _ app: String, _ on: Bool) async {
        await updateStewardSource(source["id"].str, ["app": ["app": JSON(app), "collect": JSON(on)]])
    }

    /// What the person wants a connected account's collecting agent to collect; empty for what
    /// its preset wants at first.
    package func setConnectorWant(_ id: String, _ text: String) async {
        await updateStewardSource(id, ["want": JSON(text)])
    }

    func removeStewardSource(_ s: JSON) async {
        let detail = s["connector"].isNull
            ? L.text("从它收进来的内容一起删掉，原来的文件不受影响。")
            : L.text("从它收进来的内容和它的登录一起删掉。\(s["connector"]["revoke"].str)")
        guard confirm(L.text("移除「\(s["name"].str)」？"), detail, ok: L.text("移除")) else { return }
        await root.mutate(.delete, "/api/steward/sources/\(API.q(s["id"].str))", failed: L.text("没移除"), then: loadSteward)
    }

    /// Start connecting a chat app the way the person chose (the server's first when none), with what they filled
    /// in for it; the stream brings each step.
    package func connectChannel(_ channel: String, way: String? = nil, given: [String: String] = [:]) async {
        let ask: JSON = ["way": way.map { JSON($0) } ?? .null, "given": JSON(any: given)]
        await root.mutate(.post, "/api/steward/channels/\(API.q(channel))/connect", ask, failed: L.text("没开始连接"), then: loadSteward)
    }

    /// The way to connect chat app `w` (its row of the view) they chose, the plain one until they do.
    func channelWay(_ w: JSON) -> JSON? {
        let ways = w["ways"].array
        return ways.first { $0["id"].str == stewardPanels.channelWay[w["id"].str] } ?? ways.first
    }

    /// Connect chat app `w` again after it did not, or no longer: with several ways to, or something to fill in
    /// first, those are shown to pick from; with one that asks for nothing it begins.
    package func connectChannelAgain(_ w: JSON) async {
        if w["ways"].array.count > 1 || channelWay(w)?["inputs"].array.isEmpty == false {
            stewardPanels.channelOpen.insert(w["id"].str)
        } else {
            await connectChannel(w["id"].str)
        }
    }

    /// The account that answered is the person's.
    package func confirmChannel(_ channel: String) async {
        await root.mutate(.post, "/api/steward/channels/\(API.q(channel))/confirm", failed: L.text("没提交上"), then: loadSteward)
    }

    /// Which chat app gets what nobody asked for, one of the view's `channels.push.choices`.
    @discardableResult
    package func setPushChannel(_ channel: String) async -> Bool {
        await saveStewardSettings(["pushTo": JSON(channel)])
    }

    /// The number the chat app shows on the phone, when the server asks for it.
    package func channelPin(_ channel: String, _ code: String) async {
        await root.mutate(.post, "/api/steward/channels/\(API.q(channel))/pin", ["code": JSON(code)], failed: L.text("没提交上"), then: loadSteward)
    }

    package func cancelChannel(_ channel: String) async {
        await root.mutate(.post, "/api/steward/channels/\(API.q(channel))/cancel", failed: L.text("没取消"), then: loadSteward)
    }

    /// Disconnect it, once the person confirmed (the button asks first).
    package func disconnectChannel(_ channel: String) async {
        await root.mutate(.delete, "/api/steward/channels/\(API.q(channel))", failed: L.text("没断开"), then: loadSteward)
    }

    /// Read which agent sessions are kept, the first `most`; 0 for a page of them.
    package func loadKeptSessions(most: Int = 0) async {
        let words = stewardPanels.keptWords
        let read = await Loadable.read(L.text("没读到存下的会话")) { try await api.get("/api/steward/sessions?most=\(most)&words=\(API.q(words))") }
        // Another search began meanwhile: its answer is the one to show.
        if let read, words == stewardPanels.keptWords { keptSessions = read }
    }

    /// Delete what was kept of a session, once the person confirmed; the agent's own record stays.
    package func dropKeptSession(_ row: JSON) async {
        let asked = question(L.text("删除存下的「\(row["title"].str)」？"), L.text("管家以后查不到它，也不会再读它。Agent 自己的会话记录不受影响。"), ok: L.text("删除"))
        guard root.services.effects.ask(asked) else { return }
        let shown = keptSessions.value?["rows"].array.count ?? 0
        await root.mutate(.delete, "/api/steward/sessions/\(row["n"].int ?? 0)", failed: L.text("没删掉")) {
            await loadKeptSessions(most: shown)
            await loadSteward()
        }
    }

    /// Read again which apps Notification Center has notifications of, most first, or why it
    /// can't be read (no Full Disk Access).
    func loadNotificationApps(_ source: String) async {
        let r: JSON
        do {
            r = try await api.get("/api/steward/sources/\(API.q(source))/apps")
        } catch {
            r = ["problem": Problem.of(error).json]
        }
        if notificationApps[source] != r { notificationApps[source] = r }
    }

    // MARK: Projects and handing work off

    /// Whether what the steward hands off to project `id` goes without the person's go
    /// (`projects.rows`). Nil while the steward is not set up, or for a project it does not list yet.
    package func autoDispatches(_ project: String) -> Bool? {
        guard let view, StewardSetupStage.of(view)?.holdsPages != true else { return nil }
        return view["projects"]["rows"].array.first { $0["id"].str == project }?["autoDispatch"].truthy
    }

    package func setAutoDispatch(_ project: String, _ on: Bool) async {
        await saveStewardSettings(["autoDispatch": [project: JSON(on)]])
    }

    /// Draft `d` (a row of `projects.drafts`) as it goes when sent: as the steward wrote it, but for
    /// what the person changed on it.
    package func draftChoice(_ d: JSON) -> DraftChoice { stewardPanels.drafts[d["id"].str] ?? DraftChoice(d) }

    package func changeDraft(_ d: JSON, _ change: (inout DraftChoice) -> Void) {
        var c = draftChoice(d)
        change(&c)
        stewardPanels.drafts[d["id"].str] = c == DraftChoice(d) ? nil : c
    }

    /// 项目主控, whom work in a project goes to (`projects.projectHub`): nil once deleted.
    package var projectHub: Who? { view.flatMap { Who($0["projects"]["projectHub"]["who"]) } }

    /// Why 项目主控 can take no work now and where that is put right, in the server's words.
    package var projectHubProblem: String? { view?["projects"]["projectHub"]["problem"].string }

    /// Who does a piece of work once it moves to `project` (nil: a temporary chat, which only one
    /// person can do): 项目主控 in a project; in a chat whoever it was, when one person other than 项目主控,
    /// else the Agent the person last chatted with.
    package func whoIn(_ project: String?, was who: Who?) -> Who? {
        if project != nil { return projectHub ?? who }
        if let who, who.one != nil, who != projectHub { return who }
        return view.flatMap { Who($0["followUps"]["temporaryWho"]) }
    }

    /// Whether what `choice` says goes to 项目主控, who comes with the project.
    func toProjectHub(_ choice: DraftChoice) -> Bool { choice.project != nil && choice.who != nil && choice.who == projectHub }

    /// Draft `d` in `project` instead (nil: a temporary chat). 项目主控 there takes what was for 项目主控; whom the
    /// person named is asked for again, since they were named for where it was.
    package func moveDraft(_ d: JSON, to project: String?) {
        let was = DraftChoice(d)
        changeDraft(d) {
            guard $0.project != project else { return }
            $0.project = project
            $0.who = project == was.project ? was.who : was.who == projectHub ? whoIn(project, was: was.who) : nil
        }
    }

    /// Where draft `d` goes, by name: the project, or 「临时对话」.
    func draftPlace(_ d: JSON) -> String {
        draftChoice(d).project.map { root.project($0)?.name ?? d["projectName"].str } ?? view?["projects"]["temporary"].str ?? ""
    }

    /// Whom `choice` goes to and where, those two called `who` and `place`.
    func sentence(_ choice: DraftChoice, place: String, who: String) -> String {
        choice.project == nil ? L.text("和 \(who) 的 \(place)") : toProjectHub(choice) ? L.text("交给 \(place) 的 \(who)") : L.text("在 \(place) 里交给 \(who)")
    }

    /// Where draft `d` goes, in a line: the server's words, or its card's once the person chose otherwise.
    func draftGoes(_ d: JSON) -> String {
        let to = draftChoice(d), was = DraftChoice(d)
        if to.who == was.who, to.project == was.project { return d["to"].str }
        guard let who = to.who else { return L.text("\(draftPlace(d))，\(L.text("还没选交给谁"))") }
        return Self.fill(sentence(to, place: "\u{FFFC}", who: "\u{FFFD}"), ["\u{FFFC}": draftPlace(d), "\u{FFFD}": root.name(who)])
    }

    /// `line` with each mark as its name, less the space a Chinese line has beside a card's token where the
    /// name is Chinese too.
    static func fill(_ line: String, _ names: [String: String]) -> String {
        let chinese = line.first?.isCJK == true
        return names.reduce(line) { line, name in
            var line = line
            if chinese, name.value.first?.isCJK == true { line = line.replacingOccurrences(of: " " + name.key, with: name.key) }
            if chinese, name.value.last?.isCJK == true { line = line.replacingOccurrences(of: name.key + " ", with: name.key) }
            return line.replacingOccurrences(of: name.key, with: name.value)
        }
    }

    /// Under where draft `d` goes: what happens there, as the server says it of the draft as written, or what
    /// the person has to put right first (`waits`).
    func draftNote(_ d: JSON) -> (text: String, waits: Bool)? {
        let to = draftChoice(d), was = DraftChoice(d)
        if to.who == nil, to.project != was.project { return (L.text("换了地方，重新选一下交给谁。"), true) }
        if toProjectHub(to) || to.who == nil && to.project != nil, let projectHubProblem { return (projectHubProblem, true) }
        guard to.who == was.who, to.project == nil || was.project != nil, let how = d["how"].string, !how.isEmpty else { return nil }
        return (how, false)
    }

    /// Send draft `id` as it stands, with only what the person changed.
    package func dispatchStewardDraft(_ id: String) async {
        guard let d = view?["projects"]["drafts"].array.first(where: { $0["id"].str == id }) else { return }
        let to = draftChoice(d), was = DraftChoice(d)
        var body: JSON = [:]
        if to.goal != was.goal { body["goal"] = JSON(to.goal) }
        if to.project != was.project { body["project"] = JSON(to.project ?? "") }
        if to.who != was.who || to.project != was.project, let who = to.who { body["who"] = who.json }
        if await root.mutate(.post, "/api/steward/dispatches/\(API.q(id))/send", body, failed: L.text("没派出"), then: loadSteward) != nil {
            stewardPanels.drafts[id] = nil
            root.show(L.text("已交给 \(to.who.map(root.name) ?? d["whoName"].str)"))
        }
    }

    package func declineStewardDraft(_ id: String) async {
        let title = view?["projects"]["drafts"].array.first { $0["id"].str == id }?["title"].str ?? ""
        if await root.mutate(.post, "/api/steward/dispatches/\(API.q(id))/decline", failed: L.text("没存上"), then: loadSteward) != nil {
            stewardPanels.declined.append((id: id, title: title))
        }
    }

    /// Draft `id`, which the person had let go, waits for their go again.
    package func reopenStewardDraft(_ id: String) async {
        if await root.mutate(.post, "/api/steward/dispatches/\(API.q(id))/reopen", failed: L.text("没存上"), then: loadSteward) != nil {
            stewardPanels.declined.removeAll { $0.id == id }
        }
    }

    /// Undo one thing the steward did; what could not come back (a tidied file the Trash keeps)
    /// says so in the toast.
    package func undoSteward(_ id: String) async {
        guard let r = await root.mutate(.post, "/api/steward/activity/\(API.q(id))/undo", failed: L.text("没撤销成"), then: loadSteward) else { return }
        let left = r["left"].array.map(\.str)
        root.show(left.isEmpty ? L.text("已撤销") : L.text("已撤销，有几项没能放回：\(left.joined(separator: L.text("；")))"))
    }

    /// Look at a folder now for a tidying plan, not at its next turn; it goes on its own.
    package func tidyStewardNow(_ source: String) async {
        await root.mutate(.post, "/api/steward/sources/\(API.q(source))/tidy", failed: L.text("没开始收拾"), then: loadSteward)
    }

    /// Run a waiting plan but for the changes the person left out; the toast says what was done and
    /// what was skipped and why.
    package func runStewardPlan(_ id: String) async {
        let skip = (stewardPanels.changesLeft[id] ?? []).sorted()
        guard let r = await root.mutate(.post, "/api/steward/tidy-plans/\(API.q(id))/run", ["skip": .array(skip.map { JSON($0) })], timeout: 120,
                                      failed: L.text("没收拾成"), then: loadSteward) else { return }
        stewardPanels.changesLeft[id] = nil
        let skipped = r["skipped"].array.map(\.str)
        root.show(skipped.isEmpty ? r["line"].str : L.text("\(r["line"].str)：\(skipped.joined(separator: L.text("；")))"))
    }

    /// Set a waiting plan aside, nothing done.
    package func dismissStewardPlan(_ id: String) async {
        await root.mutate(.post, "/api/steward/tidy-plans/\(API.q(id))/dismiss", failed: L.text("没存上"), then: loadSteward)
    }

    /// Delete a brief; the panel goes on with the latest. The button asks first.
    package func dropStewardBrief(_ id: String) async {
        if stewardBrief == id { stewardBrief = nil }
        await root.mutate(.delete, "/api/steward/briefs/\(API.q(id))", failed: L.text("没删掉"), then: loadSteward)
    }

    /// Clear the conversation; what the steward kept from it stays. The button asks first.
    package func clearStewardMessages() async {
        stewardPanels.declined = []
        await root.mutate(.delete, "/api/steward/messages", failed: L.text("没清空"), then: loadSteward)
    }

    /// Show the daily brief `id` (none: the latest) in the panel.
    package func showStewardBrief(_ id: String?) async {
        stewardPanels.brief = .daily
        stewardBrief = id
        root.stewardTab = .briefs
        await loadSteward()
    }

    /// Show the latest of what a row of the briefs page stands for.
    package func openBrief(_ pick: BriefPick) async {
        switch pick {
        case .daily: await showStewardBrief(nil)
        case .item(let n): await openRoutine(n)
        case .add: stewardPanels.brief = .add
        }
    }

    /// Say how another is asked for: beside the conversation, whose box takes the keyboard; over it
    /// (`over`), the page has a way there.
    package func addBrief(over: Bool) {
        stewardPanels.brief = .add
        root.stewardTab = .briefs
        if !over { stewardPanels.write() }
    }

    /// The brief or draft the page shows whole while something of its row is new; none on another page.
    var briefToSee: String? {
        guard root.screen == .steward, !root.showingSettings, root.stewardTab == .briefs,
              let row = view?["briefRows"].array.first(where: { BriefPick(row: $0) == stewardPanels.brief }), row["fresh"].truthy else { return nil }
        guard case .item(let n) = stewardPanels.brief else { return view?["brief"]["id"].string }
        return drafts(of: n).value?["draft"]["id"].string
    }

    /// What is new and shows is seen, once the person has it before them: not while Janus is behind
    /// another app (`front`). Said once for each.
    func seeBrief(front: Bool) async {
        guard front, let id = briefToSee, briefsSeen.insert(id).inserted else { return }
        do {
            try await api.post("/api/steward/briefs/\(API.q(id))/seen")
        } catch {
            // Nothing the person did: it is said again when they next look.
            briefsSeen.remove(id)
        }
    }

    /// What the briefs page shows may be gone since `before`: a change agreed to goes on to what it changed,
    /// anything else to the daily brief.
    private func settleBrief(_ before: JSON?) {
        guard case .item(let n) = stewardPanels.brief, let rows = view?["briefRows"].array else { return }
        let has = { (n: Int) in rows.contains { $0["n"].int == n } }
        guard !has(n) else { return }
        let changed = before?["routines"]["proposals"].array.first { $0["n"].int == n }?["replaces"].int
        stewardPanels.brief = changed.map { has($0) ? .item($0) : .daily } ?? .daily
        stewardDraftShown = nil
    }

    /// Mark a follow-up done, or open it again.
    package func markFollowUp(_ id: String, _ state: FollowUpState) async {
        await root.mutate(.put, "/api/steward/follow-ups/\(API.q(id))", ["state": JSON(state.rawValue)], failed: L.text("没存上"), then: loadSteward)
    }

    /// Ignore or delete follow-ups (rows of the view), one or many, as the person saw them. The notice of
    /// it takes them back, and so does ⌘Z. Whether the server took it.
    @discardableResult
    package func settleFollowUps(_ rows: [JSON], as how: SettleAs) async -> Bool {
        let place = shownTab
        let ask: JSON = ["to": JSON(how.rawValue), "followUps": .array(rows.map { ["id": $0["id"], "state": $0["state"]] })]
        guard let r = await root.mutate(.post, "/api/steward/follow-ups/settle", ask,
                                        failed: how == .dismissed ? L.text("没忽略成") : L.text("没删掉"), then: loadSteward) else { return false }
        guard let said = r["said"].string else { return true }
        guard let id = r["undo"].string else {
            root.show(said)
            return true
        }
        settled(id, as: how, in: place)
        root.show(said) { [weak self] in await self?.undoFollowUps(id) }
        return true
    }

    /// Batch `id` was settled in tab `place`: ⌘Z takes it back, unless that went out of sight before the answer came.
    func settled(_ id: String, as how: SettleAs, in place: StewardTab?) {
        if place != nil, place == shownTab { settledBatches.append(SettledBatch(id: id, how: how)) }
    }

    /// The tab the person sees, if they see the steward's page.
    var shownTab: StewardTab? { root.screen == .steward && !root.showingSettings ? root.stewardTab : nil }

    /// Take back batch `id` of `settleFollowUps`.
    package func undoFollowUps(_ id: String) async {
        // Gone first, so ⌘Z right after the notice's 「撤销」 goes on to the one before.
        settledBatches.removeAll { $0.id == id }
        do {
            let r = try await api.post("/api/steward/follow-ups/settle/\(API.q(id))/undo")
            await loadSteward()
            if let said = r["said"].string { root.show(said) }
        } catch {
            root.fail(error, context: L.text("没撤销成")) { [weak self] in await self?.undoFollowUps(id) }
        }
    }

    /// ⌘Z no longer takes back what was settled: the list it was done in is out of sight.
    func forgetSettled() { settledBatches = [] }

    /// Every follow-up on the page, top to bottom.
    private var followUpRows: [JSON] {
        let all = view?["followUps"] ?? .null
        return all["open"].array + all["settled"].array
    }

    /// The rows picked, in the page's order.
    package var pickedFollowUps: [JSON] {
        guard let ids = stewardPanels.picking?.ids else { return [] }
        return followUpRows.filter { ids.contains($0["id"].str) }
    }

    /// A click on follow-up `id` while some are picked, with ⇧ held (`range`) or not.
    package func turnFollowUp(_ id: String, range: Bool) {
        stewardPanels.picking?.turn(id, range: range, in: followUpRows.map(\.["id"].str))
    }

    /// ⌘A.
    package func pickAllFollowUps() { stewardPanels.picking?.pick(followUpRows.map(\.["id"].str)) }

    /// Ignore or delete what is picked, and be done picking once the server took it.
    package func settlePicked(as how: SettleAs) async {
        if await settleFollowUps(pickedFollowUps, as: how) { stewardPanels.picking = nil }
    }

    /// The page was read again: what is gone from it is no longer picked, and with nothing left there is
    /// nothing to pick.
    private func keepPicks() {
        let order = followUpRows.map(\.["id"].str)
        if order.isEmpty { stewardPanels.picking = nil } else { stewardPanels.picking?.keep(order) }
    }

    /// Open follow-up `row` (a row of `followUps.open` or `brief.send`) to pass on: in the project it
    /// is about, to whom Janus suggests, else to 项目主控 there; the demonstration's, to whom it went when it
    /// was recorded.
    package func prepareFollowUpSend(_ row: JSON) {
        let project = row["project"]["id"].string
        let suggested = row["suggest"]["employee"].string.map { Who.one(.employee($0)) }
        let recorded = root.tourStage.flatMap { $0.followUp == row["id"].str ? $0.doer : nil }
        stewardSend = FollowUpSend(id: row["id"].str, project: project, who: recorded ?? suggested ?? whoIn(project, was: nil), goal: row["goal"].str)
    }

    /// Send the follow-up opened by `prepareFollowUpSend` as it stands; its sheet closes once the
    /// server took it.
    package func confirmFollowUpSend() async {
        guard let s = stewardSend, s.ready else { return }
        var body: JSON = ["goal": JSON(s.goal), "project": JSON(s.project ?? "")]
        if let who = s.who { body["who"] = who.json }
        if await root.mutate(.post, "/api/steward/follow-ups/\(API.q(s.id))/send", body, failed: L.text("没交出"), then: loadSteward) != nil {
            if stewardSend?.id == s.id { stewardSend = nil }
            root.show(s.who.map { L.text("已交给 \(root.name($0))") } ?? L.text("已交出"))
        }
    }

    /// Show page `name` of the wiki in the panel.
    package func openWikiPage(_ name: String) async {
        if stewardWikiName != name { stewardWikiPage = nil }
        stewardWikiName = name
        root.stewardTab = .wiki
        await loadWikiPage()
    }

    /// Whether `page` of the list is the one open; it may have been asked for by its title alone.
    func shows(_ page: JSON) -> Bool { (stewardWikiPage?["name"].string ?? stewardWikiName) == page["name"].str }

    package func foldWiki(_ kind: String) {
        if wikiFolded.contains(kind) { wikiFolded.remove(kind) } else { wikiFolded.insert(kind) }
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
        await root.mutate(.put, "/api/steward/wiki/page", ["name": JSON(name), "text": JSON(text), "base": JSON(base)], failed: L.text("没存上"), then: loadSteward) != nil
    }

    /// Start a page of kind `kind` (one of the view's `wiki.kinds`), and open it. Whether the server took it.
    func createWikiPage(_ name: String, kind: String) async -> Bool {
        guard let r = await root.mutate(.put, "/api/steward/wiki/page", ["name": JSON(name), "kind": JSON(kind)], failed: L.text("没建成"), then: loadSteward) else { return false }
        await openWikiPage(r["name"].string ?? name)
        return true
    }

    /// Delete page `name`, once the person confirmed (the page asks first).
    func deleteWikiPage(_ name: String) async {
        if await root.mutate(.delete, "/api/steward/wiki/page?name=\(API.q(name))", failed: L.text("没删掉"), then: loadSteward) != nil, stewardWikiName == name {
            stewardWikiName = nil
            stewardWikiPage = nil
        }
    }

    /// Undo the change `commit` made to page `name`.
    func restoreWikiPage(_ name: String, commit: String) async {
        if await root.mutate(.post, "/api/steward/wiki/page/restore", ["name": JSON(name), "commit": JSON(commit)], failed: L.text("没撤销成"), then: loadSteward) != nil {
            root.show(L.text("已撤销"))
        }
    }

    /// Test the address typed in the form as the Git repository to keep the wiki in sync with,
    /// and connect it when every line passes: the form then closes; otherwise it shows the lines
    /// of the test as the server words them.
    package func testWikiRemote() async {
        guard let url = stewardWikiRemote?.url.trimmingCharacters(in: .whitespaces), !url.isEmpty, stewardWikiRemote?.testing == false else { return }
        stewardWikiRemote?.testing = true
        let r = await root.mutate(.post, "/api/steward/wiki/remote", ["url": JSON(url)], timeout: 240, failed: L.text("没测成"), then: loadSteward)
        stewardWikiRemote?.testing = false
        guard let r else { return }
        stewardWikiRemote?.checks = r["checks"].array
        if r["connected"].truthy { stewardWikiRemote = nil }
    }

    /// Stop syncing the wiki, once the person confirmed (the page asks first).
    package func disconnectWikiRemote() async {
        await root.mutate(.delete, "/api/steward/wiki/remote", failed: L.text("没断开"), then: loadSteward)
    }

    /// Sync the wiki with its repository now, not at the next interval.
    package func syncWikiNow() async {
        await root.mutate(.post, "/api/steward/wiki/remote/sync", timeout: 150, failed: L.text("没同步成"), then: loadSteward)
    }

    /// The person's answer to what the sync asks (one of `wiki.remote.ask.choices`).
    package func answerWikiRemote(_ choice: String) async {
        await root.mutate(.post, "/api/steward/wiki/remote/answer", ["choice": JSON(choice)], timeout: 150, failed: L.text("没同步成"), then: loadSteward)
    }

    /// Take a suggestion of the steward's on what the person wrote (`adopt`), or let it go.
    package func answerSuggestion(_ id: String, adopt: Bool) async {
        await root.mutate(.post, "/api/steward/suggestions/\(API.q(id))/\(adopt ? "adopt" : "dismiss")", failed: L.text("没存上"), then: loadSteward)
    }

    func forgetSteward() async {
        guard confirm(L.text("删除管家的全部数据？"), L.text("模型设置、密钥、信息源、收进来的内容、存下的会话、个人 Wiki、跟进、简报、对话和操作记录都删掉，删了就找不回来。原来的文件和同步 Wiki 的 Git 仓库不受影响。"), ok: L.text("全部删除")) else { return }
        await root.mutate(.delete, "/api/steward", failed: L.text("没删掉"), then: loadSteward)
        root.stewardTab = .today
        stewardPanels.brief = .daily
        stewardBrief = nil
        stewardDraftShown = nil
        routineDrafts = .idle
        stewardWikiName = nil
        stewardWikiPage = nil
        stewardSend = nil
        stewardRoutine = nil
        stewardWikiRemote = nil
    }
}

extension StewardStore: StreamListener {
    package func heard(_ notices: [StreamNotice]) async {
        let mine = notices.contains {
            switch $0 {
            // Whether 项目主控 can take work, and the Agent of a temporary chat, come from the other two.
            case .steward, .employees, .agent: true
            default: false
            }
        }
        if mine { await readAll() }
    }

    package func readAll() async {
        if read.asked { await loadSteward() }
    }

    /// The work it shows moved on, or what one asked was answered.
    package func listsRead() async {
        if root.screen == .steward, showsWork { await loadSteward() }
    }
}

/// The form connecting the wiki to a Git repository: the address typed, whether its test runs,
/// and the lines of the last test.
package struct WikiRemoteForm: Equatable {
    package var url = ""
    package var testing = false
    package var checks: [JSON] = []

    package init(url: String = "", testing: Bool = false, checks: [JSON] = []) {
        self.url = url
        self.testing = testing
        self.checks = checks
    }
}

/// A goal the steward drafted, as the person has it.
package struct DraftChoice: Equatable {
    package var goal: String
    /// Nil for a temporary chat.
    package var project: String?
    package var who: Who?

    /// As the steward wrote it (a row of `projects.drafts`).
    package init(_ d: JSON) {
        goal = d["goal"].str
        project = d["project"].string.flatMap { $0.isEmpty ? nil : $0 }
        who = Who(d["who"])
    }
}

extension FollowUpSend {
    /// It says what to do, and in no project also who with: a project has someone its work goes to.
    var ready: Bool { !goal.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && (project != nil || who != nil) }
}

/// What the steward's page has open and not sent yet: kept by the store so the page keeps it while
/// the person looks elsewhere (and a test can open it). Only the page's own state; nothing the
/// server knows.
@Observable @MainActor
package final class StewardPanels {
    /// The drafts the person changed and has not sent, by id.
    var drafts: [String: DraftChoice] = [:]
    /// The drafts whose goal is being edited, by id.
    package var goalsOpen: Set<String> = []
    /// The drafts just let go, which the conversation offers back until the person goes on to something else.
    package internal(set) var declined: [(id: String, title: String)] = []
    /// The draft to bring into view in the conversation, cleared once it is.
    package var draftSought: String?
    /// Counts up when something was put into the box for the person to finish: the box takes the
    /// keyboard, and a panel over the conversation steps aside.
    package private(set) var writes = 0
    /// The tidying plans opened to their changes, by id.
    package var plansOpen: Set<String> = []
    /// What the briefs page shows.
    package internal(set) var brief = BriefPick.daily
    /// The follow-ups picked, while the person picks some to ignore or delete together.
    package var picking: FollowUpPicks?
    /// The changes of a plan the person left out, by plan.
    package var changesLeft: [String: Set<Int>] = [:]
    /// The sources opened to what they read and brought in, by id.
    package var sourcesOpen: Set<String> = []
    /// What the person looks for among the agent sessions kept.
    package var keptWords = ""
    /// The session folders just added, shown a moment where they went: each with the mark that
    /// clears it, so a later add of the same folder keeps it shown for its own moment.
    private(set) var freshFolders: [String: UUID] = [:]
    /// How long a folder just added stays marked.
    @ObservationIgnored var freshFor: Duration = .seconds(4)
    /// The connectors showing what they left aside today, by source id.
    package var skippedOpen: Set<String> = []
    /// When the daily brief is written and where it goes, open over the briefs.
    package var scheduleOpen = false
    /// The chat app whose tab is in sight in the settings: the one the server says as they come, then the one
    /// they pick. None while the settings are not there.
    package var channelTab: String?
    /// The chat apps the person is about to connect: what to know before shows under each.
    package var channelOpen: Set<String> = []
    /// The way to connect it they chose (`ways`), by chat app; the first until they choose.
    package var channelWay: [String: String] = [:]

    func write() { writes += 1 }

    /// Mark `paths` as just added for `freshFor`. Each add clears only its own marks, so two adds
    /// in a row both show.
    func markFresh(_ paths: Set<String>) {
        let mark = UUID()
        for p in paths { freshFolders[p] = mark }
        Task { [weak self, freshFor] in
            try? await Task.sleep(for: freshFor)
            guard let self else { return }
            for p in paths where self.freshFolders[p] == mark { self.freshFolders[p] = nil }
        }
    }
}

/// Where a follow-up is (`FollowUpState` in `backend/crates/janus-steward/src/store/wiki.rs`).
package enum FollowUpState: String, CaseIterable {
    case open, done, dismissed, closed, deleted

    /// Of follow-up `f`; nil for one this app does not know.
    static func of(_ f: JSON) -> FollowUpState? { FollowUpState(rawValue: f["state"].str) }
}

/// What a row of the steward's activity offers (`action` of `backend/crates/janus-steward/src/view/activity.rs`):
/// undoing what it did, or looking at the brief it wrote, the daily one or one of a routine's.
enum ActivityAction: String, CaseIterable {
    case undo, brief, routine
}

/// What a row of the briefs page is (`BriefKind` in `backend/crates/janus-steward/src/view/briefs.rs`).
enum BriefKind: String, CaseIterable {
    case daily, proposal, routine

    /// Of row `r`; nil for one this app does not know.
    static func of(_ r: JSON) -> BriefKind? { BriefKind(rawValue: r["kind"].str) }
}

/// What the briefs page shows beside its list: the daily brief, what a routine wrote or a proposal, by its
/// number, or how to ask for another.
package enum BriefPick: Hashable {
    case daily, item(Int), add

    /// What `row` of `briefRows` stands for.
    init(row: JSON) { self = row["n"].int.map(BriefPick.item) ?? .daily }
}

/// How often the steward tidies a folder (`TidyEvery` in `backend/crates/janus-steward/src/lib.rs`).
enum TidyEvery: String, CaseIterable {
    case off, daily, weekly
}

/// What one change of a tidying plan does (`kind` of a plan's change, from `TidyOp` in
/// `backend/crates/janus-steward/src/tidy/mod.rs`).
enum TidyChangeKind: String, CaseIterable {
    case mkdir, move, trash

    /// Its glyph on the plan's line.
    var symbol: String {
        switch self {
        case .mkdir: "folder.badge.plus"
        case .move: "arrow.right.doc.on.clipboard"
        case .trash: "trash"
        }
    }
}

/// What a row of the steward's conversation is (`MessageKind` in `backend/crates/janus-steward/src/store/mod.rs`),
/// or the row where the older conversation was folded into a summary (`summary`, from the view).
enum StewardMessageKind: String, CaseIterable {
    case user, reply, brief, team, due, trouble, upgrade, routine, summary

    /// Of message `m`; nil for one this app does not know, shown as a reply.
    static func of(_ m: JSON) -> StewardMessageKind? { StewardMessageKind(rawValue: m["kind"].str) }
}

/// Where setting the steward up is (`setup.step` of its view, `steward/view/mod.rs`): its model,
/// the person's consent, its first source; none once it has one.
enum StewardSetupStage: String {
    case model, consent, sources

    /// Of the steward's view; nil once set up (or a step this app does not know).
    static func of(_ view: JSON) -> StewardSetupStage? { StewardSetupStage(rawValue: view["setup"]["step"].str) }

    /// The start page shows instead of the conversation: it has no model yet, or no consent. The
    /// sources are added on their own tab.
    var holdsPages: Bool { self != .sources }
}
