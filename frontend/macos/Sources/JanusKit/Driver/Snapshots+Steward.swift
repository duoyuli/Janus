import Foundation
import JanusBase

/// The `steward-` commands: the steward's pages, settings and connections driven as the person
/// uses them.
extension Snapshots {
    func steward(_ command: String, _ arg: String, stores: AppStores) async {
        let store = stores.root
        switch command {
        // The steward's page as the person uses it: a page (`steward-page conversation|briefs`, or a part
        // of the backstage page `sources|activity|wiki`), a source card opened to its settings
        // (`steward-source-open <id>`), a brief (`steward-brief <id>`, `latest`), undoing an activity
        // entry (`steward-undo <id>`), a follow-up marked as its buttons do (`steward-follow-up
        // <id> done|dismissed|open|delete`),
        // changing a source (`steward-source`), writing in the field (`steward-draft <text>`).
        // Its settings are Settings › 管家 (`open settings:steward`).
        case "steward-page":
            if let part = StewardBackstage(rawValue: arg) { store.showStewardBackstage(part) } else { store.stewardPage = StewardPage(rawValue: arg) ?? .conversation }
        case "steward-source-open": store.stewardPanels.sourcesOpen.insert(arg)
        case "steward-brief": await store.showStewardBrief(arg == "latest" ? nil : arg)
        case "steward-draft": store.stewardDraft = arg
        // Trying the model as the button does (`steward-test`), collecting as 「现在收一遍」 does
        // (`steward-collect`).
        case "steward-test": await store.testSteward()
        case "steward-collect": await store.collectSteward()
        // The steward's name as the settings set it (`steward-name 小周`, `steward-name` for the default).
        case "steward-name": await store.setStewardName(arg)
        // The daily brief's time, with the channels it also goes to switched on, and the organizing
        // interval and the nightly review's hour, as the briefs page's panel and the wiki save them
        // (`steward-brief-at 07:45`, `off`, `off briefWechat`; `steward-organize-minutes 30`, `0`;
        // `steward-revisit-at 05:00`).
        case "steward-brief-at":
            let p = arg.split(separator: " ").map(String.init)
            let at = p.first ?? ""
            await store.setStewardBrief(at: at == "off" ? "" : at, to: Dictionary(uniqueKeysWithValues: p.dropFirst().map { ($0, true) }))
        case "steward-organize-minutes": await store.setStewardOrganize(minutes: Int(arg) ?? 0)
        case "steward-revisit-at": await store.setStewardRevisit(at: arg)
        // The library and the shell switched in Settings › 管家 (`steward-library on|off`,
        // `steward-shell on|off`).
        case "steward-library": await store.setStewardSwitch("library", arg == "on")
        case "steward-shell": await store.setStewardSwitch("shell", arg == "on")
        // 「其他任务的动静也告诉我」 switched on the handoffs page (`steward-other-runs on|off`).
        case "steward-other-runs": await store.setStewardSwitch("otherRuns", arg == "on")
        // How hard its model thinks, picked in Settings › 管家 (`steward-thinking medium`).
        case "steward-thinking": await store.setStewardThinking(arg)
        // The briefs page's schedule panel opened or closed as its button and 「取消」 do
        // (`steward-schedule open`, `steward-schedule`).
        case "steward-schedule": store.stewardPanels.scheduleOpen = arg == "open"
        // A brief deleted, and the conversation cleared, as their buttons do once confirmed
        // (`steward-drop-brief <id>`, `steward-clear`).
        case "steward-drop-brief": await store.dropStewardBrief(arg)
        case "steward-clear": await store.clearStewardMessages()
        // WeChat as its tab's buttons do (`steward-wechat connect`, `cancel`, `disconnect` once
        // confirmed, `pin 123456`).
        case "steward-wechat":
            let p = arg.split(separator: " ").map(String.init)
            switch p.first {
            case "connect": await store.connectWechat()
            case "cancel": await store.cancelWechat()
            case "disconnect": await store.disconnectWechat()
            case "pin": await store.wechatPin(p.count > 1 ? p[1] : "")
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
                if p.count == 3, let s = store.steward?["sources"].array.first(where: { $0["id"].str == p[1] }) {
                    await store.connectAgain(s, at: p[2])
                }
            } else if let preset = store.steward?["setup"]["presets"].array.first(where: { $0["preset"].str == arg }) {
                store.openConnect(preset)
            }
        case "steward-connect-set":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            let v = p.count > 1 ? p[1] : ""
            switch p.first {
            case "url": store.stewardConnect?.url = v
            case "config": store.stewardConnect?.config = v
            case "pasting": store.stewardConnect?.pasting = v == "on"
            case "token": store.stewardConnect?.token = v
            case "header": store.stewardConnect?.header = v
            case "address": store.stewardConnect?.address = v
            case "password": store.stewardConnect?.password = v
            case "name": store.stewardConnect?.name = v
            case "want": store.stewardConnect?.want = v
            case "collects": store.stewardConnect?.collects = v == "on"
            default: break
            }
        case "steward-connect-login": await store.connectLogin()
        case "steward-connect-allow": await store.connectAllow()
        case "steward-connect-next": await store.connectNext()
        case "steward-connect-cancel": await store.connectCancel()
        // A connector card's skipped list opened (`steward-skipped <source>`), its first row's
        // 「以后收这类」 (`steward-collect-kind <source>`), what it wants saved as the card's field does
        // (`steward-want <source> <text>`), its sign-in out (`steward-sign-out <source>`, as
        // its button does once confirmed), the privacy rules saved (`steward-privacy <JSON body>`).
        case "steward-skipped": store.stewardPanels.skippedOpen.insert(arg)
        case "steward-collect-kind":
            if let s = store.steward?["sources"].array.first(where: { $0["id"].str == arg }),
               let row = s["connector"]["today"]["skipped"].array.first {
                await store.collectKind(arg, key: row["key"].str)
            }
        case "steward-want":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if p.count == 2 { await store.setConnectorWant(p[0], p[1]) }
        case "steward-sign-out":
            if let s = store.steward?["sources"].array.first(where: { $0["id"].str == arg }) { await store.signOutConnector(s) }
        case "steward-privacy":
            if let body = try? JSON.parse(Data(arg.utf8)) { await store.saveStewardPrivacy(body) }
        case "steward-undo": await store.undoSteward(arg)
        // The teams as their settings tab and the drafts' buttons do: a team's choice
        // (`steward-team <team> off|ask`), a draft opened to edit (`steward-goal-draft
        // <id>`, empty to close), dispatched with the goal as edited or as written (`steward-dispatch-draft
        // <id> [goal]`), a chat's sent as its sheet sends it, in a folder (empty for a new empty one)
        // with an employee or an Agent (`steward-dispatch-chat <id> <folder>|<employee:id|agent:id>`),
        // let go (`steward-decline-draft <id>`).
        case "steward-team":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { await store.setStewardTeam(p[0], access: p[1]) }
        case "steward-goal-draft": store.stewardGoalDraft = arg.isEmpty ? nil : arg
        case "steward-dispatch-draft":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if let id = p.first { await store.dispatchStewardDraft(id, goal: p.count > 1 ? p[1] : nil) }
        case "steward-dispatch-chat":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            let place = (p.count > 1 ? p[1] : "").split(separator: "|", omittingEmptySubsequences: false).map(String.init)
            if let id = p.first, place.count == 2 {
                await store.dispatchStewardDraft(id, chat: (project: place[0], with: ChatWith(place[1])))
            }
        case "steward-decline-draft": await store.declineStewardDraft(arg)
        // A folder's tidying as its card and the plan's sheet do: how often (`steward-tidy <source>
        // off|daily|weekly`), look now (`steward-tidy-now <source>`), a plan opened (`steward-plan
        // <id>`, empty to close), run but for the changes at the given indexes (`steward-run-plan
        // <id> [index…]`), set aside (`steward-dismiss-plan <id>`).
        case "steward-tidy":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { await store.updateStewardSource(p[0], ["tidy": JSON(p[1])]) }
        case "steward-tidy-now": await store.tidyStewardNow(arg)
        case "steward-plan": store.stewardPlan = arg.isEmpty ? nil : arg
        case "steward-run-plan":
            let p = arg.split(separator: " ").map(String.init)
            if let id = p.first { await store.runStewardPlan(id, skip: p.dropFirst().compactMap { Int($0) }) }
        case "steward-dismiss-plan": await store.dismissStewardPlan(arg)
        // The wiki's Git repository as its line and form do: the form opened or closed
        // (`steward-wiki-remote open|close`), an address typed (`steward-wiki-remote-url <url>`),
        // 「测试并连接」 (`steward-wiki-remote-test`), 「立即同步」 (`steward-wiki-sync`), 「断开」 once
        // confirmed (`steward-wiki-disconnect`), a choice on what it asks (`steward-wiki-answer
        // remove|keep|theirs|ours`).
        case "steward-wiki-remote": store.stewardWikiRemote = arg == "open" ? WikiRemoteForm() : nil
        case "steward-wiki-remote-url": store.stewardWikiRemote?.url = arg
        case "steward-wiki-remote-test": await store.testWikiRemote()
        case "steward-wiki-sync": await store.syncWikiNow()
        case "steward-wiki-disconnect": await store.disconnectWikiRemote()
        case "steward-wiki-answer": await store.answerWikiRemote(arg)
        case "steward-follow-up":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 {
                if p[1] == "delete" { await store.dropFollowUp(p[0]) } else if let state = FollowUpState(rawValue: p[1]) { await store.markFollowUp(p[0], state) }
            }
        // A follow-up's goal opened before it goes (`steward-follow-up-send <id> [to]`): without
        // `to`, as its first button does, to whom the server suggests (a chat with a digital
        // employee); else to the team the steward named or, when it named none, the given team or
        // the first it can go to; or, with `to` as `employee:<id>` or `agent:<id>` (and
        // `|<folder>`), to a chat with them. Sent as it stands as the sheet's button does
        // (`steward-follow-up-confirm`).
        case "steward-follow-up-send":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            let view = store.steward ?? .null
            let rows = view["followUps"]["open"].array + view["brief"]["send"].array
            if let row = rows.first(where: { $0["id"].str == p.first }) {
                let targets = view["followUps"]["sendTo"].array
                let picked = p.count > 1 ? p[1] : ""
                if picked.isEmpty, let employee = row["suggest"]["employee"].string {
                    store.prepareFollowUpSend(row, to: .chat(project: "", with: .employee(employee)))
                } else if ChatWith(picked.split(separator: "|").first.map(String.init) ?? "") != .none {
                    let parts = picked.split(separator: "|", maxSplits: 1).map(String.init)
                    store.prepareFollowUpSend(row, to: .chat(project: parts.count > 1 ? parts[1] : "", with: ChatWith(parts[0])))
                } else if let team = row["team"]["id"].string != nil ? row["team"] : picked.isEmpty ? targets.first : targets.first(where: { $0["id"].str == picked }) {
                    store.prepareFollowUpSend(row, to: .team(id: team["id"].str, name: team["name"].str))
                }
            }
        case "steward-follow-up-confirm": await store.confirmFollowUpSend()
        // A page of the wiki opened on the backstage page (`steward-wiki-open <name>`), and a
        // suggestion answered as its buttons do (`steward-suggestion <id> adopt|dismiss`).
        case "steward-wiki-open": await store.openWikiPage(arg)
        case "steward-suggestion":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { await store.answerSuggestion(p[0], adopt: p[1] == "adopt") }
        // A source changed as its card does (`steward-source <id> <json>`), such as its session folders.
        case "steward-source":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if p.count == 2, let body = try? JSON.parse(Data(p[1].utf8)) { await store.updateStewardSource(p[0], body) }
        // An app of a notifications card collected or not, as its switch does
        // (`steward-notification-app <source id> <app> on|off`).
        case "steward-notification-app":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 3, let source = store.steward?["sources"].array.first(where: { $0["id"].str == p[0] }) {
                await store.collectNotificationApp(source, p[1], p[2] == "on")
            }
        default: break
        }
    }
}
