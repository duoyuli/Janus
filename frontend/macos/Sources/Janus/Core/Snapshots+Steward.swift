import Foundation

/// The `steward-` commands: the steward's pages, settings and connections driven as the person
/// uses them.
extension Snapshots {
    static func steward(_ command: String, _ arg: String, store: AppStore) async {
        switch command {
        // The steward's page as the person uses it: a page (`steward-page home|briefs`, or a part
        // of the context page `sources|log|wiki`), a source card opened to its settings
        // (`steward-source-open <id>`), a brief (`steward-brief <id>`, `latest`), undoing a log
        // entry (`steward-undo <id>`), ticking a follow-up off (`steward-follow-up-done <id>`),
        // changing a source (`steward-source`), writing in the field (`steward-draft <text>`).
        // Its settings are Settings › 管家 (`open settings:steward`).
        case "steward-page":
            if let part = StewardContext(rawValue: arg) { store.showStewardContext(part) } else { store.stewardPage = StewardPage(rawValue: arg) ?? .home }
        case "steward-source-open": store.stewardPanels.sourcesOpen.insert(arg)
        case "steward-brief": await store.showStewardBrief(arg == "latest" ? nil : arg)
        case "steward-draft": store.stewardDraft = arg
        // Trying the model as the button does (`steward-test`), collecting as 「现在看一遍」 does
        // (`steward-collect`).
        case "steward-test": await store.testSteward()
        case "steward-collect": await store.collectSteward()
        // The steward's name as the settings set it (`steward-name 小周`, `steward-name` for the default).
        case "steward-name": await store.setStewardName(arg)
        // The daily brief's time, with the channels it also goes to switched on, and the organizing
        // interval, as the briefs page's panel and the wiki save them (`steward-brief-at 07:45`, `off`,
        // `off briefWeixin`; `steward-organize-minutes 30`, `0`).
        case "steward-brief-at":
            let p = arg.split(separator: " ").map(String.init)
            let at = p.first ?? ""
            await store.setStewardBrief(at: at == "off" ? "" : at, to: Dictionary(uniqueKeysWithValues: p.dropFirst().map { ($0, true) }))
        case "steward-organize-minutes": await store.setStewardOrganize(minutes: Int(arg) ?? 0)
        // Proactive reminders switched as their switch does once confirmed (`steward-proactive on|off`),
        // and the quiet hours saved (`steward-quiet 22:00 08:00`).
        case "steward-proactive": await store.setStewardProactive(arg == "on")
        case "steward-quiet":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { await store.setStewardQuiet(from: p[0], to: p[1]) }
        // The briefs page's schedule panel opened or closed as its button and 「取消」 do
        // (`steward-schedule open`, `steward-schedule`).
        case "steward-schedule": store.stewardPanels.scheduleOpen = arg == "open"
        // A brief deleted, and the conversation cleared, as their buttons do once confirmed
        // (`steward-drop-brief <id>`, `steward-clear`).
        case "steward-drop-brief": await store.dropStewardBrief(arg)
        case "steward-clear": await store.clearStewardMessages()
        // WeChat as its tab's buttons do (`steward-weixin connect`, `cancel`, `disconnect` once
        // confirmed, `pin 123456`).
        case "steward-weixin":
            let p = arg.split(separator: " ").map(String.init)
            switch p.first {
            case "connect": await store.connectWeixin()
            case "cancel": await store.cancelWeixin()
            case "disconnect": await store.disconnectWeixin()
            case "pin": await store.weixinPin(p.count > 1 ? p[1] : "")
            default: break
            }
        // Connecting an account as its sheet does: opened from the add menu (`steward-connect
        // github|gmail|notion|calendar|reminders|notes|custom`) or on a card again (`steward-connect
        // again:<source>:login|reads|tools`), a field typed (`steward-connect-set
        // url|config|token|header|address|password|name <value>`, `pasting on|off`), the browser's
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
            default: break
            }
        case "steward-connect-login": await store.connectLogin()
        case "steward-connect-allow": await store.connectAllow()
        case "steward-connect-next": await store.connectNext()
        case "steward-connect-cancel": await store.connectCancel()
        // A connector card's skipped list opened (`steward-skipped <source>`), its first row's
        // 「以后收这类」 (`steward-allow <source>`), its sign-in out (`steward-signout <source>`, as
        // its button does once confirmed), the privacy rules saved (`steward-privacy <JSON body>`).
        case "steward-skipped": store.stewardPanels.skippedOpen.insert(arg)
        case "steward-allow":
            if let s = store.steward?["sources"].array.first(where: { $0["id"].str == arg }),
               let row = s["connector"]["today"]["skipped"].array.first(where: { !$0["allow"].isNull }) {
                await store.allowSkipped(arg, why: row["allow"]["why"])
            }
        case "steward-signout":
            if let s = store.steward?["sources"].array.first(where: { $0["id"].str == arg }) { await store.signOutConnector(s) }
        case "steward-privacy":
            if let body = try? JSON.parse(Data(arg.utf8)) { await store.saveStewardPrivacy(body) }
        case "steward-undo": await store.undoSteward(arg)
        // The teams as their settings tab and the drafts' buttons do: a workspace's choice
        // (`steward-team <workspace> off|ask|auto`), a draft opened to edit (`steward-goal-draft
        // <id>`, empty to close), sent with the goal as edited or as written (`steward-send-draft
        // <id> [goal]`), let go (`steward-decline-draft <id>`).
        case "steward-team":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { await store.setStewardTeam(p[0], access: p[1]) }
        case "steward-goal-draft": store.stewardGoalDraft = arg.isEmpty ? nil : arg
        case "steward-send-draft":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if let id = p.first { await store.sendStewardDraft(id, goal: p.count > 1 ? p[1] : nil) }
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
        case "steward-follow-up-done": await store.tickFollowUp(arg, done: true)
        // A follow-up's goal opened before it goes, to the team the steward named or, when it
        // named none, the given one or the first it can go to (`steward-follow-up-send <id>
        // [workspace]`), and sent as it stands as 「派出」 does (`steward-follow-up-confirm`).
        case "steward-follow-up-send":
            let p = arg.split(separator: " ").map(String.init)
            let view = store.steward ?? .null
            let rows = view["today"]["followUps"].array + view["brief"]["send"].array
            if let row = rows.first(where: { $0["id"].str == p.first }) {
                let targets = view["today"]["sendTo"].array
                let team: JSON?
                if row["team"]["id"].string != nil {
                    team = row["team"]
                } else if p.count > 1 {
                    team = targets.first { $0["id"].str == p[1] }
                } else {
                    team = targets.first
                }
                if let team { store.prepareFollowUpSend(row, team: team) }
            }
        case "steward-follow-up-confirm": await store.confirmFollowUpSend()
        // A page of the wiki opened on the context page (`steward-wiki-open <name>`), and a
        // suggestion answered as its buttons do (`steward-suggestion <id> accept|dismiss`).
        case "steward-wiki-open": await store.openWikiPage(arg)
        case "steward-suggestion":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { await store.answerSuggestion(p[0], accept: p[1] == "accept") }
        // A source changed as its card does (`steward-source <id> <json>`), such as its session folders.
        case "steward-source":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if p.count == 2, let body = try? JSON.parse(Data(p[1].utf8)) { await store.updateStewardSource(p[0], body) }
        // An app of a notifications card put in a tier, as its menu does
        // (`steward-notice-app <source id> <bundle id> off|collect|judge`).
        case "steward-notice-app":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 3, let source = store.steward?["sources"].array.first(where: { $0["id"].str == p[0] }) {
                await store.setNotificationTier(source, p[1], p[2])
            }
        default: break
        }
    }
}
