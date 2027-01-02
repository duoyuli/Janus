import Foundation
import JanusBase
import JanusShell
import JanusState
import JanusSteward
import JanusWire

/// The `steward-` commands: the steward's pages, settings and connections driven as the person
/// uses them.
extension Snapshots {
    func steward(_ command: String, _ arg: String, stores: AppStores) async {
        let store = stores.root
        let steward = stores.steward
        switch command {
        // The steward's page as the person uses it: a tab of the panel beside the conversation
        // (`steward-tab today|followUps|briefs|wiki|sources|activity`, `steward-tab` closes the
        // panel, `steward-full` gives it the page or puts it back), a source opened to what it reads (`steward-source-open <id>`), a brief (`steward-brief <id>`, `latest`), undoing an activity
        // entry (`steward-undo <id>`), a follow-up marked as its buttons do (`steward-follow-up
        // <id> done|dismissed|open|delete`),
        // changing a source (`steward-source`), writing in the field (`steward-draft <text>`).
        // Its settings are Settings › 管家 (`open settings:steward`).
        case "steward-full": store.stewardPanelFull.toggle()
        case "steward-tab": store.stewardTab = arg.isEmpty ? nil : StewardTab(rawValue: arg) ?? .today
        case "steward-source-open": steward.stewardPanels.sourcesOpen.insert(arg)
        // What the sessions source's card looks for among the sessions kept (`steward-kept <words>`), and
        // one deleted as its button does once confirmed (`steward-drop-kept <n>`).
        case "steward-kept":
            steward.stewardPanels.keptWords = arg
            await steward.loadKeptSessions()
        case "steward-drop-kept":
            if let row = steward.keptSessions.value?["rows"].array.first(where: { $0["n"].int == Int(arg) }) { await steward.dropKeptSession(row) }
        case "steward-brief": await steward.showStewardBrief(arg == "latest" ? nil : arg)
        case "steward-draft": steward.stewardDraft = arg
        // Trying the model as the button does (`steward-test`), collecting as 「现在收一遍」 does
        // (`steward-collect`).
        case "steward-test": await steward.testSteward()
        case "steward-collect": await steward.collectSteward()
        // The steward's name as the settings set it (`steward-name 小周`, `steward-name` for the default).
        case "steward-name": await steward.setStewardName(arg)
        // The daily brief's time, with the channels it also goes to switched on, and the organizing
        // interval and the nightly review's hour, as the briefs page's panel and the wiki save them
        // (`steward-brief-at 07:45`, `on`, `off`, `off briefPush`; `steward-organize-minutes 30`, `0`;
        // `steward-revisit-at 05:00`).
        case "steward-brief-at":
            let p = arg.split(separator: " ").map(String.init)
            let at = p.first ?? ""
            await steward.setStewardBrief(on: at == "off" ? false : at == "on" ? true : nil, at: at.contains(":") ? at : nil, to: Dictionary(uniqueKeysWithValues: p.dropFirst().map { ($0, true) }))
        case "steward-organize-minutes": await steward.setStewardOrganize(minutes: Int(arg) ?? 0)
        case "steward-revisit-at": await steward.setStewardRevisit(at: arg)
        // How hard its model thinks, picked in Settings › 管家 (`steward-thinking medium`).
        case "steward-thinking": await steward.setStewardThinking(arg)
        // The briefs page's schedule panel opened or closed as its button and 「取消」 do
        // (`steward-schedule open`, `steward-schedule`).
        case "steward-schedule": steward.stewardPanels.scheduleOpen = arg == "open"
        // A brief deleted, and the conversation cleared, as their buttons do once confirmed
        // (`steward-drop-brief <id>`, `steward-clear`).
        case "steward-drop-brief": await steward.dropStewardBrief(arg)
        case "steward-clear": await steward.clearStewardMessages()
        // A chat channel, in its own tab, as its buttons do (`steward-channel wechat open`, `way <id>` for another way to connect,
        // `connect`, with what is filled in as `connect token=…`, `again` for 「重新连接」, `cancel`, `confirm`, `disconnect` once confirmed, `pin 123456`), and where reminders go
        // (`steward-channel wechat push`).
        case "steward-channel":
            let p = arg.split(separator: " ").map(String.init)
            guard p.count > 1 else { return }
            switch p[1] {
            case "open":
                steward.stewardPanels.channelTab = p[0]
                steward.stewardPanels.channelOpen.insert(p[0])
            case "way": steward.stewardPanels.channelWay[p[0]] = p.count > 2 ? p[2] : nil
            case "connect":
                let given = p.dropFirst(2).compactMap { f -> (String, String)? in
                    guard let at = f.firstIndex(of: "=") else { return nil }
                    return (String(f[..<at]), String(f[f.index(after: at)...]))
                }
                await steward.connectChannel(p[0], way: steward.stewardPanels.channelWay[p[0]], given: Dictionary(given) { $1 })
            case "again":
                if let w = steward.view?["channels"]["rows"].array.first(where: { $0["id"].str == p[0] }) { await steward.connectChannelAgain(w) }
            case "confirm": await steward.confirmChannel(p[0])
            case "push": await steward.setPushChannel(p[0])
            case "cancel": await steward.cancelChannel(p[0])
            case "disconnect": await steward.disconnectChannel(p[0])
            case "pin": await steward.channelPin(p[0], p.count > 2 ? p[2] : "")
            default: break
            }
        // Connecting an account as its sheet does: opened from the add menu (`steward-connect
        // github|gmail|notion|calendar|reminders|notes|custom`) or on a card again (`steward-connect
        // again:<source>:login|want|tools`), a field typed (`steward-connect-set
        // url|config|token|header|address|password|name|want <value>`, `pasting on|off`, `collects
        // on|off`), the browser's
        // sign-in (`steward-connect-login`), macOS asked (`steward-connect-allow`),
        // the main button (`steward-connect-next`), 「取消」 (`steward-connect-cancel`).
        case "steward-connect":
            if arg.hasPrefix("again:") {
                let p = arg.split(separator: ":").map(String.init)
                if p.count == 3, let s = steward.view?["sources"].array.first(where: { $0["id"].str == p[1] }) {
                    await steward.connectAgain(s, at: p[2])
                }
            } else if let preset = steward.view?["setup"]["presets"].array.first(where: { $0["preset"].str == arg }) {
                steward.openConnect(preset)
            }
        case "steward-connect-set":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            let v = p.count > 1 ? p[1] : ""
            switch p.first {
            case "url": steward.stewardConnect?.url = v
            case "config": steward.stewardConnect?.config = v
            case "pasting": steward.stewardConnect?.pasting = v == "on"
            case "token": steward.stewardConnect?.token = v
            case "header": steward.stewardConnect?.header = v
            case "address": steward.stewardConnect?.address = v
            case "password": steward.stewardConnect?.password = v
            case "name": steward.stewardConnect?.name = v
            case "want": steward.stewardConnect?.want = v
            case "collects": steward.stewardConnect?.collects = v == "on"
            default: break
            }
        case "steward-connect-login": await steward.connectLogin()
        case "steward-connect-allow": await steward.connectAllow()
        case "steward-connect-next": await steward.connectNext()
        case "steward-connect-cancel": await steward.connectCancel()
        // A connector card's skipped list opened (`steward-skipped <source>`), its first row's
        // 「以后收这类」 (`steward-collect-kind <source>`), what it wants saved as the card's field does
        // (`steward-want <source> <text>`), its sign-in out (`steward-sign-out <source>`, as
        // its button does once confirmed), the privacy rules saved (`steward-privacy <JSON body>`).
        case "steward-skipped": steward.stewardPanels.skippedOpen.insert(arg)
        case "steward-collect-kind":
            if let s = steward.view?["sources"].array.first(where: { $0["id"].str == arg }),
               let row = s["connector"]["today"]["skipped"].array.first {
                await steward.collectKind(arg, key: row["key"].str)
            }
        case "steward-want":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if p.count == 2 { await steward.setConnectorWant(p[0], p[1]) }
        case "steward-sign-out":
            if let s = steward.view?["sources"].array.first(where: { $0["id"].str == arg }) { await steward.signOutConnector(s) }
        case "steward-privacy":
            if let body = try? JSON.parse(Data(arg.utf8)) { await steward.saveStewardPrivacy(body) }
        case "steward-undo": await steward.undoSteward(arg)
        // Handing work off as the panel and the drafts' rows do: a project's switch for work that goes
        // without asking, as its page turns it once confirmed (`steward-auto-dispatch <project>
        // on|off`), a draft brought into view (`steward-draft-show <id>`),
        // changed (`steward-draft-edit <id> <JSON: goal, project (empty for a temporary chat), who>`),
        // sent as it stands (`steward-dispatch-draft <id>`), let go (`steward-decline-draft <id>`) and
        // taken up again (`steward-reopen-draft <id>`).
        case "steward-auto-dispatch":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { await steward.setAutoDispatch(p[0], p[1] == "on") }
        case "steward-draft-show": steward.stewardPanels.draftSought = arg
        case "steward-draft-edit":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            guard p.count == 2, let to = try? JSON.parse(Data(p[1].utf8)),
                  let d = steward.view?["projects"]["drafts"].array.first(where: { $0["id"].str == p[0] }) else { break }
            if let project = to["project"].string { steward.moveDraft(d, to: project.isEmpty ? nil : project) }
            steward.changeDraft(d) { c in
                if let goal = to["goal"].string { c.goal = goal }
                if let who = Who(to["who"]) { c.who = who }
            }
        case "steward-dispatch-draft": await steward.dispatchStewardDraft(arg)
        case "steward-decline-draft": await steward.declineStewardDraft(arg)
        case "steward-reopen-draft": await steward.reopenStewardDraft(arg)
        // A folder's tidying as its card and the plan's sheet do: how often (`steward-tidy <source>
        // off|daily|weekly`), look now (`steward-tidy-now <source>`), a plan opened to its changes
        // (`steward-plan <id>`, empty to close them all), run but for the changes at the given indexes (`steward-run-plan
        // <id> [index…]`), set aside (`steward-dismiss-plan <id>`).
        case "steward-tidy":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { await steward.updateStewardSource(p[0], ["tidy": JSON(p[1])]) }
        case "steward-tidy-now": await steward.tidyStewardNow(arg)
        case "steward-plan": if arg.isEmpty { steward.stewardPanels.plansOpen = [] } else { steward.stewardPanels.plansOpen.insert(arg) }
        case "steward-run-plan":
            let p = arg.split(separator: " ").map(String.init)
            if let id = p.first {
                steward.stewardPanels.changesLeft[id] = Set(p.dropFirst().compactMap { Int($0) })
                await steward.runStewardPlan(id)
            }
        case "steward-dismiss-plan": await steward.dismissStewardPlan(arg)
        // The wiki's Git repository as its line and form do: the form opened or closed
        // (`steward-wiki-remote open|close`), an address typed (`steward-wiki-remote-url <url>`),
        // 「测试并连接」 (`steward-wiki-remote-test`), 「立即同步」 (`steward-wiki-sync`), 「断开」 once
        // confirmed (`steward-wiki-disconnect`), a choice on what it asks (`steward-wiki-answer
        // remove|keep|theirs|ours`).
        case "steward-wiki-remote": steward.stewardWikiRemote = arg == "open" ? WikiRemoteForm() : nil
        case "steward-wiki-remote-url": steward.stewardWikiRemote?.url = arg
        case "steward-wiki-remote-test": await steward.testWikiRemote()
        case "steward-wiki-sync": await steward.syncWikiNow()
        case "steward-wiki-disconnect": await steward.disconnectWikiRemote()
        case "steward-wiki-answer": await steward.answerWikiRemote(arg)
        case "steward-follow-up":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 {
                if let how = p[1] == "delete" ? .deleted : SettleAs(rawValue: p[1]) {
                    let all = steward.view?["followUps"] ?? .null
                    let rows = all["open"].array + all["settled"].array + (steward.view?["brief"]["send"].array ?? [])
                    if let row = rows.first(where: { $0["id"].str == p[0] }) { await steward.settleFollowUps([row], as: how) }
                } else if let state = FollowUpState(rawValue: p[1]) { await steward.markFollowUp(p[0], state) }
            }
        // A follow-up's goal opened before it goes, as its button does (`steward-follow-up-send
        // <id>`): in the project it is about, to whom the server suggests. Changed as the sheet's
        // sentence does (`steward-follow-up-to <project>|loose [who, as JSON]`), sent as it stands
        // (`steward-follow-up-confirm`).
        case "steward-follow-up-send":
            let view = steward.view ?? .null
            if let row = (view["followUps"]["open"].array + view["brief"]["send"].array).first(where: { $0["id"].str == arg }) { steward.prepareFollowUpSend(row) }
        case "steward-follow-up-to":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            guard let place = p.first, var to = steward.stewardSend else { break }
            to.project = place == "loose" ? nil : place
            to.who = p.count == 2 ? (try? JSON.parse(Data(p[1].utf8))).flatMap { Who($0) } : steward.whoIn(to.project, was: to.who)
            steward.stewardSend = to
        case "steward-follow-up-confirm": await steward.confirmFollowUpSend()
        // A routine or a proposal as its buttons do (`steward-routine <n>
        // agree|decline|pause|resume|delete|run`), shown on the briefs page (`steward-routine <n> open [draft]`), how to
        // ask for another shown there (`steward-brief-add`),
        // its form shown (`steward-routine <n> edit`), and saved with some of its fields changed
        // (`steward-routine-save <n> <JSON: name, look, deliver, trigger>`).
        case "steward-routine":
            let p = arg.split(separator: " ").map(String.init)
            guard p.count >= 2, let n = Int(p[0]) else { break }
            if let act = RoutineAct(rawValue: p[1]) {
                await steward.actOnRoutine(n, act)
            } else if p[1] == "open" {
                await steward.openRoutine(n, draft: p.count > 2 ? p[2] : nil)
            } else if p[1] == "edit" {
                steward.stewardRoutine = steward.view?["routines"]["list"].array.first { $0["n"].int == n }
            }
        case "steward-brief-add": steward.addBrief(over: arg == "over")
        case "steward-routine-save":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            guard p.count == 2, let n = Int(p[0]), let changed = try? JSON.parse(Data(p[1].utf8)),
                  let row = steward.view?["routines"]["list"].array.first(where: { $0["n"].int == n }) else { break }
            var body = RoutineDraft(row, offered: row["trigger"]["sources"].strings).body
            for field in ["name", "look", "deliver", "trigger"] where changed[field].exists { body[field] = changed[field] }
            if await steward.saveRoutine(n, body) { steward.stewardRoutine = nil }
        // A page of the wiki opened in the panel (`steward-wiki-open <name>`), and a
        // suggestion answered as its buttons do (`steward-suggestion <id> adopt|dismiss`).
        case "steward-wiki-open": await steward.openWikiPage(arg)
        case "steward-suggestion":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { await steward.answerSuggestion(p[0], adopt: p[1] == "adopt") }
        // A source changed as its card does (`steward-source <id> <json>`), such as its session folders.
        case "steward-source":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if p.count == 2, let body = try? JSON.parse(Data(p[1].utf8)) { await steward.updateStewardSource(p[0], body) }
        // An app of a notifications card collected or not, as its switch does
        // (`steward-notification-app <source id> <app> on|off`).
        case "steward-notification-app":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 3, let source = steward.view?["sources"].array.first(where: { $0["id"].str == p[0] }) {
                await steward.collectNotificationApp(source, p[1], p[2] == "on")
            }
        default: break
        }
    }
}
