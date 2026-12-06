import AppKit
import SwiftUI

/// Development aid: with `JANUS_SNAPSHOT_DIR` set, the app reads one command per line from
/// `<dir>/cmd` and saves pictures of its own window, so screens can be checked without screen
/// recording rights (docs/operations/20261031-testing.md#macos_app).
///
///     open inbox | open steward | open run:<id> | open home:<ws> | open settings:<tab> (library:skill|library:mcp for the library's tabs; updates|host-env|weixin for a section of a pane) | page board|audit|team|task:<id>|agent:<id>
///     workspace <id> | brief <id> (its settings, or its shared material) | loop-new <id> | host-hide <path> on|off | host-defaults | host-try <command>
///     role <id> | agent-edit <id>|new | mcp-edit new|<name>|catalog:<pick> [json] | close-sheet (done once no sheet is left) | doc <path> | size <w>x<h> | shot <name>
///     fold usage|review|tasks|all|<task>|row:<id> [open|closed]
///     snooze-first | wake-all | ignore <entry key> | close-window | state <name> (writes <name>.json: inbox and Dock state)
///     back | forward (the toolbar's arrows, ⌘[ and ⌘]) | shot-frame <name> (the main window with its title bar and toolbar)
///     reload (settings, library and runs read again) | swipe <dy> | wheel <notches> (a trackpad swipe or a mouse wheel on the conversation, up when positive)
///     appearance light|dark|system | review <task> | window <title prefix> (which window `shot` takes)
///     inbox-act <entry key>:<action> (clicks a quick answer of that inbox entry, actions from 0) | density detail|summary | draft task:<id>|agent:<id> <text>
///     card-pick <key> <option> | card-note <key> <text> | card-field <key> <field> <JSON> | card-send <key> [decline|cancel] (a waiting card of the open run)
///     send-key commandReturn|return | press return|shift-return|command-return|escape (into the first composer) | update-channel stable|rc
///     feedback (Settings › 反馈) | feedback-send <text> (as its button sends it, with version and system info)
///     agent-setup home|settings (「让 Agent 来配置」's popover there; no place closes it)
@MainActor
enum Snapshots {
    /// The proposal whose card in run `r` is still open, as a click on that card names it.
    @MainActor private static func openProposal(_ r: RunModel) -> Int? {
        r.shown.lines.values.lazy.compactMap { line -> Int? in
            if case .proposal(let p) = line, p.state == .open { return p.proposal }
            return nil
        }.first
    }

    /// Windows with a sheet on them, as AppKit has it: a sheet still closing is counted.
    private static var sheets: Int { NSApp.windows.filter { $0.attachedSheet != nil }.count }

    /// The window `shot` pictures when set: the first visible one whose title starts with it.
    private static var target: String?

    private static let dir = ProcessInfo.processInfo.environment["JANUS_SNAPSHOT_DIR"].flatMap { $0.isEmpty ? nil : $0 }
    /// Driven by a test (`JANUS_SNAPSHOT_DIR` set).
    static var active: Bool { dir != nil }

    static func start(_ model: AppModel) {
        guard let dir else { return }
        let cmd = URL(fileURLWithPath: dir).appendingPathComponent("cmd")
        Task { @MainActor in
            while true {
                try? await Task.sleep(nanoseconds: 100_000_000)
                guard let text = try? String(contentsOf: cmd, encoding: .utf8), !text.isEmpty else { continue }
                try? "".write(to: cmd, atomically: true, encoding: .utf8)
                let lines = text.split(separator: "\n").map(String.init)
                for (i, line) in lines.enumerated() {
                    await run(line, model: model, dir: dir)
                    try? await Task.sleep(nanoseconds: settle(after: line, before: i + 1 < lines.count ? lines[i + 1] : nil))
                }
            }
        }
    }

    /// How long the app settles between two commands of a batch: a picture waits for the page to
    /// draw what the commands before it opened; anything else only lets the views update. Writing
    /// the state ends a batch, so nothing waits after it.
    static func settle(after line: String, before next: String?) -> UInt64 {
        guard let next, !line.hasPrefix("state") else { return 0 }
        return next.hasPrefix("shot") ? 900_000_000 : 200_000_000
    }

    /// Which start page the app shows, for a test.
    private static func phaseName(_ p: Backend.Phase) -> String {
        switch p {
        case .starting: "starting"
        case .ready: "ready"
        case .failed: "failed"
        case .stale: "stale"
        case .held: "held"
        }
    }

    private static func run(_ line: String, model: AppModel, dir: String) async {
        let parts = line.split(separator: " ", maxSplits: 1).map(String.init)
        guard parts.count >= 1 else { return }
        guard let store = model.store else {
            // Not connected to a server yet (an app still starting its own): only `state` answers,
            // with the start page's phase, so a test waiting for the connection keeps asking instead
            // of waiting on a batch that nothing answers; `stop-running` is that page's button.
            if parts[0] == "stop-running" { await model.stopRunningAndStart() }
            if parts[0] == "state" {
                let j: JSON = ["connections": .null, "backend": JSON(phaseName(model.backend.phase))]
                try? j.data(pretty: true).write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(parts.count > 1 ? parts[1] : "state").json"))
            }
            return
        }
        let arg = parts.count > 1 ? parts[1] : ""
        let kv = arg.split(separator: ":", maxSplits: 1).map(String.init)
        switch parts[0] {
        case "open":
            switch kv.first {
            case "run": store.open(.run(kv.last ?? ""))
            case "inbox": store.open(.inbox)
            case "chats": store.open(.chats)
            // The settings panel covers the window: the person closes it before going elsewhere.
            case "steward": store.showingSettings = false; store.open(.steward)
            case "home": store.open(.home(kv.last ?? ""))
            case "settings":
                // A pane (`settings:steward`), or a section of one (`settings:updates`, `settings:host-env`,
                // `settings:weixin`, `settings:privacy`).
                switch kv.last {
                case "host-env": store.openSettings(.hostEnv)
                case let section? where SettingsSection(rawValue: section) != nil: store.openSettings(SettingsSection(rawValue: section)!)
                // The library's tabs: `library:skill`, `library:mcp`.
                case let tab? where tab.hasPrefix("library:"):
                    store.openLibrary(AppStore.LibraryKind(rawValue: String(tab.dropFirst("library:".count))) ?? .skill)
                default: store.openSettings(AppStore.SettingsTab(rawValue: kv.last ?? "") ?? .agents)
                }
            default: break
            }
        case "page":
            guard let r = store.run else { return }
            switch kv.first {
            case "audit": r.page = .audit
            case "task": r.page = .task(kv.last ?? "")
            case "agent": r.page = .agent(kv.last ?? "")
            case "replay": r.replay = Int(kv.last ?? "") ?? 1; r.page = .board
            default: r.page = .board; r.replay = nil
            }
        // The group's side panel (`side tasks|files|topic:T1`) and 「@你」 (`mention`),
        // as the person clicks them.
        case "side":
            guard let r = store.run else { return }
            switch kv.first {
            case "files": r.side = .files
            case "topic": r.side = .topic(kv.last ?? "")
            default: r.side = .tasks
            }
            r.sideShown = true
        // A collaborator's session in the group's place (`focus T2`), or the group again (`focus`).
        case "focus":
            // As a session tab does: a task's work log with its topic, or the lead's with the lists.
            guard let r = store.run else { return }
            r.showSession(arg.isEmpty ? nil : arg)
        // The goal's popover (`goal`), and a new goal sent from it (`goal 只加除法`).
        case "goal":
            guard let r = store.run else { return }
            if arg.isEmpty { r.goalOpen = true } else { await r.act(.goal(arg)) }
        case "mention":
            // As the button does, from any tab.
            guard let r = store.run else { return }
            r.nextMention(r.shown.feed.mentions)
        // Open or close the board's folded parts (`fold usage|review|tasks|all|T3 open|closed`),
        // or a row of the conversation on screen by its id (`fold row:-25 open`), which a picture
        // alone cannot reach.
        case "fold":
            guard let r = store.run else { return }
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            let open = p.count < 2 || p[1] != "closed"
            switch p.first {
            case "usage": r.usageOpen = open
            case "review": r.reviewOpen = open
            case "tasks": for t in r.shown.orderedTasks { r.taskOpen[t.id] = open }
            case "all":
                r.usageOpen = open; r.reviewOpen = open
                for t in r.shown.orderedTasks { r.taskOpen[t.id] = open }
            case let id? where id.hasPrefix("row:"):
                if let row = Int(id.dropFirst(4)) { r.chatOpen[r.shownSession, default: [:]][row] = open }
            case let id? where !id.isEmpty: r.taskOpen[id] = open
            default: break
            }
        // The person's own scrolling on the conversation on screen: one trackpad swipe of `dy`
        // points, up when positive, sent as the gesture's phases (`swipe`); or a mouse wheel turned
        // `dy` notches, which has no phases (`wheel`).
        case "swipe", "wheel":
            guard let dy = Int32(arg).map({ max(-2000, min(2000, $0)) }),
                  let content = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain })?.contentView else { return }
            // The conversation is what lies under the middle of the page, right of the sidebar; the
            // tallest scroll view is the fallback (a short conversation can be shorter than the
            // sidebar's list).
            func scrollViews(_ v: NSView) -> [NSScrollView] { (v as? NSScrollView).map { [$0] } ?? [] + v.subviews.flatMap(scrollViews) }
            var hit = content.hitTest(NSPoint(x: content.bounds.width * 0.45, y: content.bounds.height * 0.5))
            while let v = hit, !(v is NSScrollView) { hit = v.superview }
            guard let chat = (hit as? NSScrollView)
                ?? scrollViews(content).max(by: { ($0.documentView?.frame.height ?? 0) < ($1.documentView?.frame.height ?? 0) }) else { return }
            if parts[0] == "wheel" {
                for _ in 0..<abs(dy) {
                    guard let cg = CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: dy > 0 ? 3 : -3, wheel2: 0, wheel3: 0) else { return }
                    if let e = NSEvent(cgEvent: cg) { chat.scrollWheel(with: e) }
                    try? await Task.sleep(nanoseconds: 16_000_000)
                }
                return
            }
            for (phase, delta) in [(CGScrollPhase.began, Int32(0)), (.changed, dy / 2), (.changed, dy - dy / 2), (.ended, 0)] {
                guard let cg = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0) else { return }
                cg.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
                cg.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(phase.rawValue))
                if let e = NSEvent(cgEvent: cg) { chat.scrollWheel(with: e) }
                try? await Task.sleep(nanoseconds: 16_000_000)
            }
        // The new-chat page as the person uses it: who with (`chat-with agent:<id>` or `role:<id>`),
        // a project folder (`chat-folder <path>`, empty for none), a control to start with
        // (`chat-control <id> <value>`), what is written (`chat-draft`)
        // and 发送 (`chat-send`); 在这里对话 on a folder (`chat-in <path>`), and 试聊 in Settings ›
        // 数字员工 (`try-chat <role>`).
        case "chat-with": store.chatWith = ChatWith(arg)
        case "chat-folder": await store.useChatFolder(arg)
        case "chat-control":
            let parts = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if parts.count == 2 { store.chatPicks[parts[0]] = parts[1] }
        case "chat-in": store.chatIn(arg)
        case "chat-draft": store.chatDraft = arg
        case "chat-send": await store.startChat()
        case "try-chat": await store.tryChat(role: arg)
        // Read settings, the library and the run list again, as a fresh launch would: what a test
        // wrote through the API (instead of the app's own editors) shows up.
        case "reload":
            await store.loadSetup(); await store.loadLibrary(); await store.loadLoops(); await store.loadRuns(); await store.loadAdapters(quiet: true)
        // The editor is a sheet of the settings panel, as when a person opens it from there.
        case "role": if arg == "new" { store.newRole() } else if let r = store.role(arg) { store.editRole(r.json) }
        case "workspace": store.editingWorkspace = store.workspace(arg)?.json
        // 本机环境 as the person changes it: `host-hide <path> on|off`, `host-defaults`, `host-try <command>`.
        case "host-hide":
            let p = arg.split(separator: " ").map(String.init)
            if store.hostEnv == nil { _ = await store.loadHostEnv() }
            if let path = p.first { await store.hideFromAgents(HostEnv.with(store.hostHidden, path, hide: p.last == "on")) }
        case "host-defaults": await store.hideFromAgents(nil)
        case "host-try": _ = await store.tryOnHost(arg)
        // Workspace `arg`'s shared material, in its own sheet.
        case "brief": store.editingBrief = store.workspace(arg)?.json
        // The form for a new Loop in workspace `arg`.
        case "loop-new": store.editingLoop = AppStore.blankLoop(arg)
        // A note of a workspace's team memory, in its sheet: `memory <id>` (its page must have shown).
        case "memory": store.editingMemory = store.memories.values.flatMap { $0["memories"].array }.first { $0["id"].str == arg }
        // Consolidate a workspace's team memory now, as the button on its page does.
        case "consolidate": await store.consolidate(arg)
        // The library's MCP editor: `mcp-edit new|<name>|catalog:<pick> [json]`.
        case "mcp-edit":
            let p = arg.split(separator: " ").map(String.init)
            store.openLibrary(.mcp)
            if let pick = p.first, pick.hasPrefix("catalog:") {
                await store.addPick("mcp", String(pick.dropFirst("catalog:".count)))
            } else {
                await store.editMcp(store.libraryItems.first { $0["kind"].str == "mcp" && $0["name"].str == p.first }, json: p.last == "json")
            }
        // The agent editor: `agent-edit <id>` or `agent-edit new [kind auth [template]]`.
        case "agent-edit":
            let args = arg.split(separator: " ").map(String.init)
            if args.first == "new" {
                store.editAgent(.new(kind: args.dropFirst().first ?? "codex", auth: args.dropFirst(2).first, template: args.dropFirst(3).first == "template"))
            } else { store.editAgent(.existing(arg)) }
        // A digital employee's picture from an image file, cropped and saved the way the editor
        // does: `avatar <role> <path>`, or `avatar <role> none` to take it back to the initials.
        case "avatar":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if p.count == 2 {
                let image = p[1] == "none" ? nil : try? Data(contentsOf: URL(fileURLWithPath: p[1]))
                if p[1] == "none" || image != nil { try? await store.setAvatar(p[0], image: image) }
            }
        // The open chat's proposal of digital employees, driven as the person does:
        // `proposal-open` opens the sheet, `proposal-edit <n>` clicks employee n on the card (the
        // sheet opens on it, being changed), `proposal-set <n> name|desc|group|prompt <text>`
        // types into its field, `proposal-revert <n>` drops the change, `proposal-toggle <n>`
        // ticks or unticks one, `proposal-agent <id>` picks the agent, `proposal-create` creates
        // the ticked ones, `proposal-decline` declines the card still open.
        case "proposal-open": if let r = store.run, let open = openProposal(r) { await store.openProposal(r, open) }
        case "proposal-edit": if let r = store.run, let open = openProposal(r) { await store.openProposal(r, open, edit: arg) }
        case "proposal-set":
            let p = arg.split(separator: " ", maxSplits: 2).map(String.init)
            let keys: [String: WritableKeyPath<RoleDraft, String>] = ["name": \.name, "desc": \.desc, "group": \.group, "prompt": \.prompt]
            if p.count == 3, let key = keys[p[1]] {
                if store.proposalSheet?.edits[p[0]] == nil, let r = store.proposalSheet?.roles.first(where: { $0.n == p[0] }) { store.proposalSheet?.edits[p[0]] = r.draft }
                store.proposalSheet?.edits[p[0]]?[keyPath: key] = p[2]
            }
        case "proposal-revert": store.proposalSheet?.edits[arg] = nil
        case "proposal-toggle":
            if store.proposalSheet?.picked.contains(arg) == true { store.proposalSheet?.picked.remove(arg) } else { store.proposalSheet?.picked.insert(arg) }
        case "proposal-agent": store.proposalSheet?.connection = arg
        case "proposal-create": await store.createProposed()
        case "proposal-decline": if let r = store.run, let open = openProposal(r) { await store.declineProposal(r, proposal: open) }
        // A group's menu: `group-bind <group>|<agent>`, `group-rename <from>|<to>`.
        case "group-bind":
            let p = arg.components(separatedBy: "|")
            if p.count == 2 { await store.bindRoleGroup(p[0], connection: p[1]) }
        case "group-rename":
            let p = arg.components(separatedBy: "|")
            if p.count == 2 { await store.renameRoleGroup(p[0], to: p[1]) }
        // Settings › 数字员工 › 找招聘顾问….
        case "recruiter-chat": await store.chatWithRecruiter()
        case "close-sheet":
            store.guide.shown = false; store.closeRoleEditor(); store.closeProposal(); store.editingWorkspace = nil; store.editingBrief = nil; store.editingLoop = nil; store.editingMemory = nil; store.editingMcp = nil; store.showingSettings = false
            model.permissions.dismissReview()
            // Done once the sheets are off the windows: a window shows one sheet at a time, and the
            // next command (`role <id>` above all) opened its own while the last one was still
            // closing on a loaded Mac, and it never showed. A sheet whose view went with the
            // settings (the agent editor) closes only once the settings are gone.
            let end = Date().addingTimeInterval(10)
            while sheets > 0, Date() < end { try? await Task.sleep(nanoseconds: 20_000_000) }
        case "snooze-first":
            if let e = store.inbox.open.first(where: \.canWait) { await store.inbox.snooze(e.key, until: Date().addingTimeInterval(3600), store: store) }
        case "wake-all": for e in store.inbox.later { await store.inbox.wake(e.key, store: store) }
        case "ignore": await store.inbox.ignore(arg, store: store)
        case "close-window": NSApp.windows.first { $0.isVisible && $0.canBecomeMain }?.close()
        // The steward's page as the person uses it: a page (`steward-page home|briefs`, or a part
        // of the context page `sources|log|wiki`), a source card opened to its settings
        // (`steward-source-open <id>`), a brief (`steward-brief <id>`, `latest`), undoing a log
        // entry (`steward-undo <id>`), ticking a follow-up off (`steward-follow-up-done <id>`),
        // changing a source (`steward-source`), writing in the field (`steward-draft <text>`).
        // Its settings are Settings › 管家 (`open settings:steward`).
        case "steward-page":
            if let part = StewardContext(rawValue: arg) { store.showStewardContext(part) } else { store.stewardPage = StewardPage(rawValue: arg) ?? .home }
        case "steward-source-open": store.stewardSourcesOpen.insert(arg)
        case "steward-brief": await store.showStewardBrief(arg == "latest" ? nil : arg)
        case "steward-draft": store.stewardDraft = arg
        // Trying the model as the button does (`steward-test`), collecting as 「现在看一遍」 does
        // (`steward-collect`).
        case "steward-test": await store.testSteward()
        case "steward-collect": await store.collectSteward()
        // Janus's time zone as Settings › 通用 chooses it (`time-zone Asia/Tokyo`, `time-zone` for the system's).
        case "time-zone": await store.setTimeZone(arg)
        // The time zone panel opened with something typed in its search (`time-zone-search shang`),
        // or closed (`time-zone-search`).
        case "time-zone-search":
            store.timeZoneQuery = arg
            store.timeZonePicker = !arg.isEmpty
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
        case "steward-schedule": store.stewardScheduleOpen = arg == "open"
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
        // github|gmail|notion|custom`) or on a card again (`steward-connect again:<source>:login|reads|tools`),
        // a field typed (`steward-connect-set url|config|token|header|clientId|clientSecret|name <value>`,
        // `pasting on|off`), 「验证」 (`steward-connect-send`), the browser's sign-in (`steward-connect-login`),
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
            case "clientId": store.stewardConnect?.clientId = v
            case "clientSecret": store.stewardConnect?.clientSecret = v
            case "name": store.stewardConnect?.name = v
            default: break
            }
        case "steward-connect-send":
            if let c = store.stewardConnect { await store.connectSend(["token": JSON(c.token), "header": JSON(c.header)]) }
        case "steward-connect-login": await store.connectLogin()
        case "steward-connect-next": await store.connectNext()
        case "steward-connect-cancel": await store.connectCancel()
        // A connector card's skipped list opened (`steward-skipped <source>`), its first row's
        // 「以后收这类」 (`steward-allow <source>`), its sign-in out (`steward-signout <source>`, as
        // its button does once confirmed), the privacy rules saved (`steward-privacy <JSON body>`).
        case "steward-skipped": store.stewardSkippedOpen.insert(arg)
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
        // 反馈: open its pane as Help › 反馈问题… does, or send text as its button does (no browser while a test drives).
        case "feedback": store.openSettings(.feedback)
        // The guide as its buttons drive it: opened again from Settings › 通用 (`guide`), closed
        // (`guide-close`), its language switch (`guide-language zh-Hans|en`). Copying is left out:
        // it writes the person's clipboard.
        case "guide": store.replayGuide()
        case "guide-close": store.guide.close()
        case "guide-language": if let l = AppLanguage(rawValue: arg) { await store.chooseLanguage(l) }
        // 「让 Agent 来配置」 opened where it sits (`agent-setup home|settings`), or closed (`agent-setup`).
        case "agent-setup": store.agentSetupOpen = AgentSetupPlace(rawValue: arg)
        case "feedback-send": store.sendFeedback(arg, withInfo: true)
        case "steward-goal-draft": store.stewardGoalDraft = arg.isEmpty ? nil : arg
        case "steward-send-draft":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if let id = p.first { await store.sendStewardDraft(id, goal: p.count > 1 ? p[1] : nil) }
        case "steward-decline-draft": await store.declineStewardDraft(arg)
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
        case "back": store.back()
        case "forward": store.goForward()
        // Look at both appearances without changing the system's.
        case "appearance": NSApp.appearance = arg == "light" ? NSAppearance(named: .aqua) : arg == "dark" ? NSAppearance(named: .darkAqua) : nil
        case "state":
            // What the app shows, for checks that a picture cannot make: the inbox, the menu bar,
            // the settings it loaded, and what it derived for the open run (the end-to-end test
            // compares these with the server, docs/operations/20261031-testing.md#product_e2e).
            let entries = { (xs: [InboxEntry]) in
                JSON.array(xs.map { ["key": JSON($0.key), "run": JSON($0.run), "kind": JSON($0.kind), "title": JSON($0.title), "sub": JSON($0.sub),
                                     "canWait": JSON($0.canWait), "actions": JSON($0.actions.map(\.label))] })
            }
            let ids = { (xs: [JSON]) in JSON.array(xs.map { ["id": $0["id"], "phase": $0["phase"], "pill": $0["pill"], "status": $0["status"], "label": JSON(runLabel($0).0), "origin": $0["origin"], "loopId": $0["loopId"]] }) }
            // Runs as a list draws them: also how many wait in each (the sidebar's number beside a
            // chat) and the pill a task record shows (`RunRows.label`).
            let runRows = { (xs: [JSON]) in JSON.array(zip(ids(xs).array, xs).map { row, r in
                var row = row
                row["waiting"] = JSON(store.inbox.waiting(run: r["id"].str))
                row["shown"] = JSON(RunRows.label(r, store: store).0)
                row["origin"] = r["origin"]
                // A chat in a project folder has the folder's name at the row's end.
                row["folder"] = r["folder"]
                return row
            }) }
            var j: JSON = [
                "screen": JSON(String(describing: store.screen)), "settings": JSON(store.showingSettings),
                "toast": store.toast.map { JSON($0) } ?? .null,
                // 返回 and 前进: the pages each way, as the screen above is written.
                "history": ["back": JSON.array(store.backStack.map { JSON(String(describing: Optional($0))) }),
                            "forward": JSON.array(store.forwardStack.map { JSON(String(describing: Optional($0))) }), "canGoBack": JSON(store.canGoBack)],
                "settingsTab": JSON(store.settingsTab.rawValue),
                // Which sheet of a workspace is open: its settings or its shared material.
                "editingWorkspace": store.editingWorkspace?["id"] ?? .null, "editingBrief": store.editingBrief?["id"] ?? .null,
                // 本机环境 as the settings page shows it: tools found, others found, what is shared.
                "hostEnv": store.hostEnv.map { ["hidden": JSON.array(store.hostHidden.map(JSON.init)), "defaults": $0["defaults"], "janusHome": $0["janusHome"]] } ?? .null,
                // 手机访问 as the settings page shows it: the switch and the paired devices.
                "lanAccess": store.lanAccess ?? .null, "devices": JSON.array(store.devices),
                "hostTry": store.hostTry ?? .null, "permissionsReview": JSON(model.permissions.reviewPresented),
                "open": entries(store.inbox.open), "later": entries(store.inbox.later),
                "dock": JSON(NSApp.activationPolicy() == .regular),
                // Windows with a sheet on them (`close-sheet` waits for none).
                "sheets": JSON(sheets),
                "windows": JSON(NSApp.windows.filter { $0.isVisible && $0.canBecomeMain }.count),
                "connections": ids(store.connections), "roles": ids(store.roles.map(\.json)), "workspaces": ids(store.workspaces.map(\.json)), "runs": ids(store.runs),
                "claudeEnvironments": .object(Dictionary(uniqueKeysWithValues: store.connections.filter {
                    store.envAuth($0["kind"].str, $0["auth"].str)
                }.map { ($0["id"].str, $0["envText"]) })),
                // The open agent editor's environment text, as the person sees it.
                "agentEditorEnv": store.agentEditorEnv.map(JSON.init) ?? .null,
                "chats": runRows(store.chats),
                // The new-chat page as shown: who with, its name and permission mode, the controls
                // it starts with as labelled, the project
                // folder and the server's line and warnings for it, and the recent project folders.
                "newChat": { () -> JSON in
                    let pick = store.chatPick
                    let (name, permission) = store.chatLabel(pick)
                    return ["with": JSON(pick.stored), "name": JSON(name), "permission": JSON(permission), "folder": JSON(store.chatFolder),
                            "controls": JSON.array(store.chatControls.map { JSON($0.label) }),
                            "line": store.chatFolderNote?["line"] ?? .null, "warnings": store.chatFolderNote?["warnings"] ?? .array([]),
                            "folders": JSON.array(store.chatFolders.map { $0["name"] }), "draft": JSON(store.chatDraft)]
                }(),
                // Each chat's title as the sidebar has it (its first message; empty before one).
                "chatTitles": .object(Dictionary(store.chats.map { ($0["id"].str, $0["goal"]) }, uniquingKeysWith: { a, _ in a })),
                // Every workspace's Loops as the app shows them: what each is doing and how it reads.
                "loops": JSON.array(store.loops.map {
                    ["id": $0["id"], "run": $0["run"], "workspace": $0["workspace"], "name": $0["name"], "phase": $0["status"]["phase"],
                     "wakes": $0["status"]["wakes"], "label": JSON(LoopText.phase($0).0),
                     "schedule": JSON(LoopText.schedule($0)), "asked": LoopText.asked($0).map(JSON.init) ?? .null]
                }),
                // The steward's page as the app last read it, and the tab shown.
                "steward": store.steward ?? .null, "stewardPage": JSON(store.stewardPage.rawValue), "stewardContext": JSON(store.stewardContext.rawValue),
                // The connect sheet: the step shown, the connection as the server last said, the
                // preview, and why the last request was refused.
                "stewardConnect": store.stewardConnect.map { c in
                    ["preset": c.preset["preset"], "step": JSON(c.key), "ready": JSON(c.ready), "busy": JSON(c.busy),
                     "flow": c.flow ?? .null, "preview": c.preview ?? .null, "error": c.error.map { JSON($0) } ?? .null]
                } ?? .null,
                "stewardSkippedOpen": JSON.array(store.stewardSkippedOpen.sorted().map { JSON($0) }),
                "stewardSourcesOpen": JSON.array(store.stewardSourcesOpen.sorted().map { JSON($0) }),
                "stewardGoalDraft": store.stewardGoalDraft.map { JSON($0) } ?? .null,
                // The wiki page open (its name, and the page as the app last read it), and the
                // follow-up opened to send (`id`, `team`, `goal`).
                "stewardWikiName": store.stewardWikiName.map { JSON($0) } ?? .null, "stewardWikiPage": store.stewardWikiPage ?? .null,
                "stewardSend": store.stewardSend.map { ["id": JSON($0.id), "team": JSON($0.team), "goal": JSON($0.goal)] } ?? .null,
                // The guide: whether it shows and was seen, the line it gives to copy, the app's
                // language, and the first steps the server counts.
                "guide": ["shown": JSON(store.guide.shown), "seen": JSON(store.guide.seen), "prompt": store.byAgent["prompt"], "language": JSON(L.serverLanguage),
                          "steps": JSON.array(store.onboarding.map { ["id": JSON($0.step.rawValue), "text": JSON($0.text), "done": JSON($0.done)] })],
                // 「让 Agent 来配置」: where its popover is open and the line it shows and copies.
                "agentSetup": ["open": store.agentSetupOpen.map { JSON($0.rawValue) } ?? .null, "prompt": store.byAgent["prompt"]],
                // 反馈: whether its pane is open, what is written in it and the GitHub page it last opened.
                "feedback": ["open": JSON(store.showingSettings && store.settingsTab == .feedback), "text": JSON(store.feedbackText),
                             "link": store.feedbackLink.map { JSON($0.absoluteString) } ?? .null],
                "stewardDraft": JSON(store.stewardDraft), "stewardScheduleOpen": JSON(store.stewardScheduleOpen), "stewardTest": store.stewardTest ?? .null,
                "notificationApps": .object(store.notificationApps),
                // Settings › 通用 › 时区 as read from the server, and the zone the app writes its own dates in.
                "timeZone": store.timeZone ?? .null, "timeZoneMatches": store.timeZonePicker ? JSON.array(TimeZoneSearch.matches(store.timeZone?["zones"].array ?? [], store.timeZoneQuery.trimmingCharacters(in: .whitespaces)).map { $0["id"] }) : .null, "appZone": JSON(NSTimeZone.default.identifier),
                "sendKey": JSON(SendKeySetting.shared.value.rawValue),
                // Settings › 通用 › 更新: whether updates install themselves.
                "autoUpdate": JSON(Updater.shared.automatic),
                "updateChannel": JSON(Updater.shared.channel.rawValue),
                // Whether this app would update itself: never while a test drives it.
                "updateEnabled": JSON(Updater.shared.enabled),
                // Settings › 数字员工 as listed: each group's title and its employees, in order.
                // The digital employee being edited, whether its editor offers 招聘顾问 (a new one), and
                // what it shows of leading: whether it may and the line under the switch.
                "editingRole": store.editingRole.map { ["id": $0["id"], "offersRecruiter": JSON(store.offersRecruiter($0)),
                                                        "canLead": store.roleEditorJudged?["canLead"] ?? .null,
                                                        "leadNote": store.roleEditorJudged?["leadNote"] ?? .null] } ?? .null,
                // The new-chat page and the workspace editor list them the same way.
                "setupLimits": ["slots": JSON(store.maxSlots), "brief": JSON(store.briefLimit)],
                "roleGroups": JSON.array(store.servedRoleGroups.map { g in
                    ["group": g["group"], "title": g["title"], "roles": g["roles"]]
                }),
                // The proposal sheet as shown: whose chat, each employee (number, name, lead, whether
                // the name is taken), the groups they are listed under and which are ticked.
                "proposalSheet": store.proposalSheet.map { p in
                    ["chat": JSON(p.chat), "error": p.error.map(JSON.init) ?? .null, "connection": JSON(p.connection),
                     "picked": JSON.array(p.picked.sorted().map(JSON.init)), "focus": p.focus.map(JSON.init) ?? .null,
                     "edits": .object(p.edits.mapValues(\.json)),
                     "roles": JSON.array(p.roles.map { r -> JSON in ["n": JSON(r.n), "name": JSON(r.name), "lead": JSON(r.lead), "existing": JSON(r.existing)] }),
                     "groups": JSON.array(p.proposal.groups.map { g -> JSON in ["title": JSON(g.title), "roles": JSON.array(g.roles.map(JSON.init))] })]
                } ?? .null,
                // The digital employees whose own picture the app has loaded, with its size in pixels.
                "avatars": .object(AvatarImages.shared.images.mapValues { img in
                    JSON(img.representations.first.map { $0.pixelsWide } ?? 0)
                }),
                // Each workspace's team memory as its page shows it: the notes (kind, title, the
                // line under them, the lines beside them), the notes a consolidation took out, and
                // the consolidation, by workspace.
                "memories": .object(store.memories.mapValues { m in
                    ["notes": JSON.array(m["memories"].array.map {
                        ["id": $0["id"], "kind": $0["kindLabel"], "tone": JSON(MemoryText.tone($0).rawValue), "title": $0["title"], "hook": $0["hook"], "source": JSON(MemoryText.source($0)),
                         "facts": JSON.array(MemoryText.facts($0).map(JSON.init))]
                     }),
                     "takenOut": JSON.array(m["takenOut"].array.map { $0["id"] }),
                     "running": m["consolidation"]["running"], "last": m["consolidation"]["last"]["run"]]
                }),
                // What each consolidation page shown lists: the notes it changed (what it did,
                // whether still so), whether it can be undone and what undoing it did.
                "dreamChanges": .object(store.dreamChanges.mapValues { d in
                    ["changes": JSON.array(d["changes"].array.map { ["id": $0["id"], "did": $0["did"], "tone": JSON(MemoryText.didTone($0).rawValue), "still": $0["still"]] }),
                     "canUndo": d["canUndo"], "undone": d["undone"]]
                }),
                "editingMemory": store.editingMemory?["id"] ?? .null,
                // The task records each workspace page read, by workspace.
                "histories": .object(store.histories.mapValues { runRows($0.runs) }),
                // Each workspace's count in the sidebar (its goals' and its Loops' open items).
                "sidebar": .object(Dictionary(uniqueKeysWithValues: store.workspaces.map { w in
                    (w.id, JSON(store.inbox.waiting(workspace: w.id)))
                })),
                // The open workspace page as shown: what waits on the person, one row per goal or
                // Loop, and the task records listed below it (those waiting are not listed again).
                "home": {
                    guard case .home(let id) = store.screen, let w = store.workspace(id) else { return .null }
                    let waiting = store.waiting(in: w)
                    let hidden = Set(waiting.map(\.id))
                    let knowledge = HomeView.knowledge(w, store: store)
                    let rows: [JSON] = waiting.map { w -> JSON in
                        let loop: JSON = w.loop?["id"] ?? .null
                        return ["run": JSON(w.id), "loop": loop, "label": JSON(w.label), "items": JSON(w.entries.count)]
                    }
                    let history: [JSON] = store.histories[id]?.runs ?? []
                    let records: [JSON] = history.filter { !hidden.contains($0["id"].str) }.map { $0["id"] }
                    let loops: [JSON] = store.loops(of: id).map { $0["id"] }
                    let focused = NSApp.windows.contains { $0.firstResponder is ComposerField.TextView && $0.isVisible && $0.canBecomeMain }
                    var home: [String: JSON] = ["waiting": JSON.array(rows), "records": JSON.array(records)]
                    // What the two tiles beside the name say, the Loops in the order of their
                    // column, and whether the goal box has the keyboard.
                    home["brief"] = JSON(knowledge.brief)
                    home["memory"] = JSON(knowledge.memory)
                    home["loops"] = JSON.array(loops)
                    home["goalFocused"] = JSON(focused)
                    return .object(home)
                }(),
                // Each Agent card's runtime line as the settings page shows it
                // (docs/architecture/20261031-adapters.md#api_shape): what the server says, the
                // state word the line derives, what its version menu holds, and — for a failed
                // install — exactly the two texts the popover shows (the server-worded reason and
                // Janus's own recent steps), so a test can check neither names the install tool.
                "adapters": JSON.array(store.adapters["adapters"].array.map { a in
                    ["id": a["id"], "current": a["current"], "versions": JSON.array(a["versions"].array.map { $0["version"] }),
                     "pinned": a["pinned"], "latest": a["latest"], "job": a["job"],
                     "state": JSON(AdapterText.state(a, seen: store.autoUpdateSeen)),
                     "menuShown": JSON(!a["line"]["menu"].array.isEmpty),
                     "menu": JSON.array(a["line"]["menu"].array.map { item -> JSON in
                         item["action"].str == "use" ? JSON("switch:\(item["version"].str)") : JSON("resume:\(a["latest"].str)")
                     }),
                     "reason": a["job"]["detail"], "recent": a["line"]["notes"]]
                }),
                // The library's MCP tab as shown: the code-mode switch.
                "mcp": ["codeMode": JSON(store.codeMode)],
                // The library's skill tab as shown: the sources' auto-update switch, the router
                // guide's catalog mode and order, the groups by where the skills came from, and each
                // skill's usage line and hints.
                "skills": [
                    "autoUpdate": JSON(store.autoUpdateSources),
                    "searched": JSON(Library.searched(store.library)),
                    "groups": JSON.array(Library.skillGroups(store.library, skills: store.libraryItems.filter { $0["kind"].str == "skill" }).map {
                        ["key": JSON(LibraryView.key($0.origin)), "items": JSON.array($0.items.map { $0["name"] })]
                    }),
                    "items": JSON.array(Library.catalogOrder(store.library, skills: store.libraryItems.filter { $0["kind"].str == "skill" }).map {
                        ["name": $0["name"], "sessions": $0["uses"]["sessions"], "usage": JSON(Library.usage($0, now: L.nowMs())),
                         "hints": JSON.array($0["hints"].array.map { $0["kind"] }), "hintText": $0["hintTexts"],
                         "warning": $0["warning"]]
                    }),
                ],
            ]
            if let r = store.run {
                let s = r.state
                // The proposals of digital employees drawn in the lead's conversation, as their
                // cards read: where each stands, who is on it and who was made from it.
                let proposals = JSON.array(ChatCard.rows(run: r, st: r.shown, info: r.shown.session(.agent("lead")), target: .agent("lead")).compactMap { row -> JSON? in
                    guard case .item(let e, _) = row, case .proposal(let p)? = r.shown.lines[e.seq] else { return nil }
                    return ["proposal": JSON(p.proposal), "title": JSON(p.title), "state": JSON(p.state.rawValue), "status": JSON(p.status),
                            "roles": JSON.array(p.roles.map { JSON($0.name) }), "created": JSON.array(p.created.map { JSON($0.name) })]
                })
                j["run"] = [
                    "id": JSON(r.id), "loaded": JSON(r.loaded), "live": JSON(r.live), "readOnly": .bool(r.readOnly), "page": JSON(String(describing: r.page)),
                    // What the run's menu and the group's header offer, as the server allows at the shown position.
                    "allowed": .object(r.shown.allowed.answers.mapValues { .bool($0["ok"].bool ?? false) }),
                    // The cards waiting on the person, each with the answer its controls would send now
                    // and the needs it still lacks (what keeps its submit button off).
                    "cards": JSON.array(r.state.cards.map { c in
                        let d = r.drafted(c)
                        return ["key": JSON(c.key), "kind": JSON(c.kind.rawValue), "body": d?.body ?? .null,
                                "missing": JSON.array((d?.missing ?? []).map { JSON($0.title) })]
                    }),
                    "resumeNote": JSON(r.shown.resumeNote),
                    "tokenNote": JSON(r.shown.tokenNote),
                    // How much of the run's whole log the app read: none until a page needs it.
                    "log": r.log.map { JSON($0.count) } ?? .null,
                    // The audit page's system rules, kept or not.
                    "audit": JSON.array(r.state.audit.map { ["text": JSON($0.0), "ok": .bool($0.1), "note": JSON($0.2)] }),
                    // The group header's status and the members' rows, as drawn.
                    "capsule": JSON(r.shown.capsule.text),
                    "members": JSON.array(r.shown.members.map { ["id": JSON($0.id), "phase": JSON($0.phase.rawValue), "line": JSON($0.line), "stats": JSON($0.stats)] }),
                    // The group as drawn: each post in the lead's conversation (kind, by, task, text,
                    // whether it waits on the person), each task's topic, who is at work, and the
                    // composer's addressee (docs/architecture/20261031-frontend.md#run_group).
                    "group": JSON.array(ChatCard.rows(run: r, st: r.shown, info: r.shown.session(.agent("lead")), target: .agent("lead")).compactMap { row -> JSON? in
                        guard case .post(_, let p, _, _) = row else { return nil }
                        return Self.post(p)
                    }),
                    "topics": .object(r.shown.feed.topics.mapValues { JSON.array($0.map(Self.post)) }),
                    "mentions": JSON(r.shown.feed.mentions.count),
                    "side": JSON(String(describing: r.side)),
                    "focus": r.focus.map(JSON.init) ?? .null,
                    "jump": r.jump.map { JSON($0.row) } ?? .null,
                    "git": r.shown.page.git.map { g in .object(["from": JSON(g.from), "to": JSON(g.to),
                        "targets": .array(g.targets.map { .object(["label": JSON($0.label), "chosen": .bool($0.chosen)]) })]) } ?? .null,
                    "goalNow": r.shown.run.goalNow.map(JSON.init) ?? .null,
                    "goalOpen": JSON(r.goalOpen),
                    "chat": JSON(r.isChat), "dream": JSON(r.isDream),
                    "proposals": proposals,
                    // The side panel's 交付物 under 文件.
                    "deliverables": JSON.array(r.shown.page.delivered.map { JSON($0.path) }),
                    "written": JSON.array(r.shown.page.written.map { JSON($0.path) }),
                    // A consolidation's outcome as its page shows it.
                    "consolidated": s.consolidated,
                    // A Loop's page as shown: its Loop, the count in its header and the dispatched runs listed.
                    "loop": r.isLoop ? {
                        let l = store.loop(ofRun: r.id) ?? .null
                        return ["id": l["id"], "title": l["title"], "phase": l["status"]["phase"], "state": l["state"],
                                "dispatchedCount": JSON(LoopText.dispatchedCount(l)),
                                "dispatched": JSON.array(r.loopDispatched.map { ["id": $0["id"], "key": $0["dispatchKey"], "status": $0["status"]] }),
                                // Where each wake starts and ends in its session, with the lines drawn there.
                                "marks": JSON.array(s.session(.agent("lead")).evs.filter { [.loopWoke, .loopSlept].contains($0.type) }.map { e in
                                    let text: String = switch s.lines[e.seq] {
                                    case .divider(let t, _, _, _)?: t
                                    case .note(let t, _)?: t
                                    default: ""
                                    }
                                    return ["seq": JSON(e.seq), "type": JSON(e.type.rawValue), "text": JSON(text)]
                                })]
                    }() : .null,
                    // What each session's composer holds, by session (`task:T1`, `agent:lead`).
                    "drafts": .object(Dictionary(uniqueKeysWithValues: r.sessionDrafts.map { ($0.key.label, JSON($0.value)) })),
                    "draftImages": .object(Dictionary(uniqueKeysWithValues: r.sessionImages.map { ($0.key.label, JSON($0.value.count)) })),
                    // Each task's conversation and the lead's, as their cards lay them out: the rows in
                    // turns at the display level chosen, what the composer suggests for its draft and the
                    // live preview (docs/architecture/20261031-frontend.md#session_turns).
                    "conversations": .object(Dictionary(uniqueKeysWithValues: (s.orderedTasks.map { (SessionTarget.task($0.id), s.session(.task($0.id))) } + [(SessionTarget.agent("lead"), s.session(.agent("lead")))]).map { target, info in
                        let draft = r.sessionDrafts[target] ?? ""
                        let live = r.preview[target.label]
                        // What the server offered for this very draft (an answer for an earlier one is stale).
                        let offered = r.suggestions[target].flatMap { $0.draft == draft ? $0 : nil }
                        return (target.label, [
                            "rows": JSON.array(ChatCard.rows(run: r, st: s, info: info, target: target).map(Self.row)),
                            "suggestions": JSON.array((offered?.rows ?? []).map { ["label": JSON($0.label), "group": $0.group.map(JSON.init) ?? .null] }),
                            "ghost": offered?.ghost.map(JSON.init) ?? .null,
                            // The message Esc takes back, and the label under each message bubble shown.
                            "retract": info.retract.map { JSON($0.id) } ?? .null,
                            "bubbles": JSON.array(ChatCard.rows(run: r, st: s, info: info, target: target).flatMap { row -> [JSON] in
                                guard case .item(let e, _) = row, case .bubbles(let items)? = s.lines[e.seq] else { return [] }
                                return items.map { ["text": JSON($0.text), "via": JSON($0.via)] }
                            }),
                            "preview": ["text": JSON(live?.text ?? ""), "tools": JSON(live?.tools.count ?? 0)],
                            // The context meter beside the session's controls, as drawn.
                            "meter": info.usage.map { JSON($0.meter) } ?? .null,
                            "meterTone": info.usage.map { JSON($0.tone.rawValue) } ?? .null,
                            // The controls under the composer as drawn: their labels, and whether
                            // they show and can be switched (`ControlsState`).
                            "controls": JSON.array(info.controls.map { JSON($0.label) }),
                            "controlsState": JSON(info.controlsState.rawValue),
                        ] as JSON)
                    })),
                    "status": JSON(s.run.status.rawValue), "paused": JSON(s.run.paused), "delivered": JSON(s.result != nil),
                    "goal": JSON(s.run.goal), "queuePosition": r.queuePosition.map { JSON($0) } ?? .null,
                    "accepted": JSON(s.result?.accepted != nil), "events": JSON(r.replay ?? r.lastSeq),
                    // The delivery under review as its card shows it (docs/architecture/20261031-frontend.md#review).
                    "review": s.result.map { res -> JSON in
                        let d = Delivery(res)
                        let strings = { (xs: [String]) in JSON.array(xs.map { JSON($0) }) }
                        let stage = s.review?.stage
                        return ["stage": JSON(stage.map { String(describing: $0) }), "actions": .bool(stage.map(r.offersReview) ?? false), "n": JSON(d.n),
                                "headline": JSON(d.headline), "decisions": strings(d.decisions), "merge": JSON(d.merge?.rawValue),
                                "changed": strings(d.changed), "requests": strings((s.review?.requests ?? []).map(\.text)),
                                "signals": JSON.array((s.review?.signals ?? []).map { ["source": JSON(String(describing: $0.source)), "text": JSON($0.text)] }),
                                "tasks": strings((s.delivery?.tasks ?? []).map(\.task)), "facts": JSON(s.delivery?.facts ?? ""),
                                "rows": JSON.array((s.delivery?.tasks ?? []).map { ["task": JSON($0.task), "metrics": JSON($0.metrics), "markers": strings($0.markers), "open": .bool($0.needsAttention), "strength": JSON($0.strength.text)] })]
                    } ?? .null,
                    // The check lines as the app holds them where they show: each event's (a result
                    // card, the audit page, a task's trace), each task page's rows and its independent
                    // verifications', and each delivery row's (docs/interfaces/20261031-http_api.md#run_view).
                    "checkLines": [
                        "byEvent": .object(Dictionary(uniqueKeysWithValues: s.checks.map { (String($0.key), JSON.array($0.value.map(Self.check))) })),
                        "evidence": .object(s.evidence.mapValues { e in
                            ["rows": JSON.array(e.rows.map { Self.check($0.line) }),
                             "verifications": JSON.array(e.verifications.map { JSON.array($0.checks.map(Self.check)) })] as JSON
                        }),
                        "delivery": .object(Dictionary(uniqueKeysWithValues: (s.delivery?.tasks ?? []).map { ($0.task, JSON.array($0.checks.map(Self.check))) })),
                    ],
                    "tasks": JSON.array(s.orderedTasks.map { t in
                        ["id": JSON(t.id), "status": JSON(t.status.rawValue), "agent": JSON(t.agent), "attempts": JSON(t.attempts.count),
                         "verdict": JSON(t.verdict?.rawValue), "question": JSON(t.question?.question),
                         "git": JSON(s.session(.task(t.id)).git)]
                    }),
                    "inbox": JSON.array(s.inbox.map { ["kind": JSON($0.kind), "key": JSON($0.key), "task": JSON($0.task)] }),
                    "agents": .object(s.agents.mapValues { JSON($0.phase.rawValue) }),
                    "tokens": r.usage.run.tokens.total.map { JSON($0) } ?? .null,
                    // The collaborators' time as the usage section words it, and the numbers behind it.
                    "subtaskTime": JSON(r.usage.words.rows.first { $0.label == L.text("子任务") }?.value),
                    "subtaskMs": ["work": JSON(r.usage.time.workMs), "verify": JSON(r.usage.time.verifyMs), "rework": JSON(r.usage.time.reworkMs)],
                    // The run card's wall-clock time right now, from the same displayed ledger and
                    // live judgement as the view: the end-to-end test checks it advances by the
                    // second without new events (docs/operations/20261031-testing.md#product_e2e).
                    "elapsedMs": r.elapsedMs(at: L.nowMs()).map { JSON($0) } ?? .null,
                    // Where the run works and where its accepted result went, as the delivery shows it.
                    "worktree": JSON(s.run.repo.isEmpty ? nil : s.run.cwd), "branch": JSON(s.run.branch.isEmpty ? nil : s.run.branch), "merged": .bool(s.run.merged),
                    // The blocks the last agent message is drawn as (`MarkdownText`).
                    "lastReply": JSON.array(MD.blocks(s.events.last { $0.type == .agentMessage }?.data["text"].str ?? "").map { JSON(block($0)) }),
                    "conversation": ChatProbe.json,
                ]
            }
            try? j.data(pretty: true).write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(arg.isEmpty ? "state" : arg).json"))
        case "doc": if let run = store.run { ArtifactWindow.open(run: run, path: arg, title: (arg as NSString).lastPathComponent) } else { ArtifactWindow.open(path: arg) }
        case "window": target = arg.isEmpty ? nil : arg
        // The longest scroll view on screen scrolled to its end, as the person scrolls to what is
        // below the fold (the last cards of Settings › 管家).
        case "scroll-end":
            if let v = longestScroll(), let d = v.documentView {
                v.contentView.scroll(to: NSPoint(x: 0, y: d.isFlipped ? max(0, d.frame.height - v.contentView.bounds.height) : 0))
                v.reflectScrolledClipView(v.contentView)
            }
        // 「显示更早的」 above the conversation on screen: a batch more of its older rows built.
        case "earlier":
            guard let r = store.run else { return }
            let t = r.shownSession
            let rows = ChatCard.rows(run: r, st: r.shown, info: r.shown.session(t), target: t)
            r.chatFrom[t] = ChatWindow.earlier(ChatScroll.ids(rows), from: r.chatFrom[t])
        // The display level, as the conversation's picker sets it: the server lays the open run's
        // conversations out again at it.
        case "density":
            UserDefaults.janus.set(arg, forKey: ChatDensity.key)
            store.run?.chatOpen = [:]
            store.run?.loadServed()
        // The send key, as Settings › 通用 saves it.
        case "send-key": SendKeySetting.shared.value = SendKey(rawValue: arg) ?? .standard
        // The automatic update switch, as Settings › 通用 › 更新 saves it.
        case "auto-update": Updater.shared.automatic = arg != "off"
        case "update-channel": Updater.shared.channel = Updater.Channel(rawValue: arg) ?? .stable
        // The MCP tab's code-mode switch, as the library saves it.
        case "code-mode": await store.setCodeMode(arg != "off")
        // The Skill tab's switch for updating GitHub sources on their own.
        case "sources-auto-update": await store.setAutoUpdateSources(arg != "off")
        // A key press in the first composer of the key window, through the same handler as typing.
        case "press":
            let flags: NSEvent.ModifierFlags = arg == "shift-return" ? .shift : arg == "command-return" ? .command : []
            let (key, code): (String, UInt16) = arg == "escape" ? ("\u{1b}", 53) : ("\r", 36)
            if let v = composer(), let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: v.window?.windowNumber ?? 0,
                                                             context: nil, characters: key, charactersIgnoringModifiers: key, isARepeat: false, keyCode: code) {
                v.window?.makeFirstResponder(v)
                v.keyDown(with: e)
            }
        // Type into a session's composer: `draft task:<id>|agent:<id> <text>`.
        case "draft":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if let run = store.run, let target = p.first.flatMap(SessionTarget.init(label:)) { run.sessionDrafts[target] = p.count > 1 ? p[1] : "" }
        // A waiting card of the open run, by its key, as its controls fill it: `card-pick <key> <option>`,
        // `card-note <key> <text>`, `card-field <key> <field> <JSON value>`; `card-send <key>` presses
        // its submit button, `card-send <key> decline|cancel` that button of a form.
        case "card-pick", "card-note", "card-field", "card-send":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            guard let run = store.run, let key = p.first, let card = run.state.cards.first(where: { $0.key == key }) else { break }
            let rest = p.count > 1 ? p[1] : ""
            switch parts[0] {
            case "card-pick": run.picks[key] = rest.isEmpty ? nil : rest
            case "card-note": run.notes[key] = rest
            case "card-field":
                let f = rest.split(separator: " ", maxSplits: 1).map(String.init)
                var form = run.forms[key] ?? [:]
                if let name = f.first { form[name] = (try? JSON.parse(Data((f.count > 1 ? f[1] : "null").utf8))) ?? .null }
                run.forms[key] = form
            default: await run.answer(card, action: rest.isEmpty ? nil : rest)
            }
        // By the entry's key, not its place: other runs come and go in the inbox meanwhile.
        case "inbox-act":
            if kv.count == 2, let n = Int(kv[1]), let e = store.inbox.open.first(where: { $0.key == kv[0] }), n < e.actions.count {
                await store.inbox.act(e, e.actions[n], store: store)
            }
        // The review window for a task's latest diff, in the open run.
        case "review":
            if let run = store.run, let a = run.state.artifacts.last(where: { $0.task == arg && $0.kind == "git_diff" }) { DiffWindow.open(run: run, artifact: a) }
        case "paste":
            // Paste an image file into the first composer of the key window, through the same
            // handler as ⌘V, from a pasteboard of its own (the person's clipboard is untouched).
            let pb = NSPasteboard(name: .init("janus-snapshot-paste"))
            pb.clearContents()
            pb.writeObjects([URL(fileURLWithPath: arg) as NSURL])
            composer()?.takeImages(from: pb)
        case "size":
            let wh = arg.split(separator: "x").compactMap { Double($0) }
            if wh.count == 2, let w = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil }) {
                w.setFrame(NSRect(x: 40, y: 40, width: wh[0], height: wh[1]), display: true)
            }
        case "shot":
            // A sheet is its own window, and so is an open popover; picture the frontmost one.
            let wins = NSApp.windows.filter { $0.isVisible && $0.contentView != nil }
            let named = target.flatMap { t in wins.first { $0.title.hasPrefix(t) } }
            let popover = wins.first { String(describing: type(of: $0)).contains("Popover") }
            guard let w = named ?? wins.first(where: { $0.isSheet }) ?? popover ?? wins.first(where: { $0.isKeyWindow })
                ?? wins.first(where: { $0.canBecomeMain }) ?? wins.first, let v = w.contentView else { return }
            let url = URL(fileURLWithPath: dir).appendingPathComponent("\(arg.isEmpty ? "shot" : arg).png")
            // The window server's picture of our own window is what is really on screen;
            // cacheDisplay is the fallback and loses translucent fills (laid on the window
            // background instead).
            // Without screen recording rights the window server may hand back a blank picture.
            // A quiet test's windows are transparent, and asking the window server could prompt
            // for screen recording: it draws them itself.
            if !QuietWindows.on, let cg = windowImage(w.windowNumber), !blank(cg) {
                try? NSBitmapImageRep(cgImage: cg).representation(using: .png, properties: [:])?.write(to: url)
            } else if let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) {
                v.cacheDisplay(in: v.bounds, to: rep)
                try? opaque(rep, as: w.effectiveAppearance).representation(using: .png, properties: [:])?.write(to: url)
            }
        // The main window with its title bar and toolbar (the back and forward arrows), drawn by the
        // app itself, so it needs no screen recording rights.
        case "shot-frame":
            guard let frame = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain })?.contentView?.superview,
                  let rep = frame.bitmapImageRepForCachingDisplay(in: frame.bounds) else { return }
            frame.cacheDisplay(in: frame.bounds, to: rep)
            try? opaque(rep, as: frame.effectiveAppearance).representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(arg.isEmpty ? "frame" : arg).png"))
        default: break
        }
    }

    /// The first composer of the key window (or the first visible one).
    /// A block as the state names it: its kind, and for a table its header, for code its language.
    /// One conversation row as the test reads it: its kind, and what it shows in words.
    /// A post as the end-to-end test compares it with the server's.
    static func post(_ p: Post) -> JSON {
        ["seq": JSON(p.seq), "kind": JSON(p.kind.rawValue), "by": JSON(p.by), "task": JSON(p.task), "title": JSON(p.title),
         "text": JSON(p.text), "you": .bool(p.you), "settled": JSON(p.settled)]
    }

    /// A check line as the end-to-end test compares it with the server's.
    static func check(_ c: CheckView) -> JSON {
        ["mark": JSON(c.mark.rawValue), "method": JSON(c.method.text), "help": JSON(c.method.help), "criterion": JSON(c.criterion),
         "evidence": JSON(c.evidence), "voice": JSON(c.voice)]
    }

    static func row(_ r: Conversation.Row) -> JSON {
        switch r {
        case .section(let e, let injected, _): return ["kind": "section", "type": JSON(e.type.rawValue), "injected": JSON.array(injected.map { JSON($0.data["channel"].string ?? $0.type.rawValue) })]
        case .item(let e, _): return ["kind": "item", "type": JSON(e.type.rawValue), "seq": JSON(e.seq)]
        case .head(let id, let t, let open, _):
            return ["kind": "head", "id": JSON(id), "agent": JSON(t.agent), "open": open.map { JSON.bool($0) } ?? .null, "running": JSON(t.running), "stats": JSON(t.stats)]
        case .activity(let id, let es, let open, _, _): return ["kind": "activity", "id": JSON(id), "calls": JSON(es.count), "open": open.map { JSON.bool($0) } ?? .null]
        case .text(let id, let es, let reply, let folded, _):
            return ["kind": reply ? "reply" : "text", "id": JSON(id), "text": JSON(es.map { $0.data["text"].str }.joined()), "folded": Self.folded(folded)]
        case .edits(_, let files, _): return ["kind": "edits", "files": JSON.array(files.map { ["path": JSON($0.path), "added": JSON($0.added), "removed": JSON($0.removed)] })]
        case .post(let id, let p, let folded, _): return ["kind": "post", "id": JSON(id), "post": post(p), "folded": Self.folded(folded)]
        }
    }

    /// How the summary shows a row in brief: its opening and whether it is open; null when whole.
    static func folded(_ f: Conversation.Folded?) -> JSON {
        f.map { ["brief": JSON($0.text), "open": .bool($0.open)] } ?? .null
    }

    private static func block(_ n: MDDoc.Node) -> String {
        switch n {
        case .heading(let level, _): return "heading\(level)"
        case .para: return "para"
        case .list(let ordered, _, _): return ordered ? "ordered" : "list"
        case .code(let lang, _): return "code:" + lang
        case .quote: return "quote"
        case .table(let header, _, _): return "table:" + header.joined(separator: ",")
        case .rule: return "rule"
        case .image: return "image"
        }
    }

    /// The first composer of the key window, or of another visible window when the key one has
    /// none: scenarios share the app, and a sheet another one left open (a note, the shared
    /// material) is the key window then.
    private static func composer() -> ComposerField.TextView? {
        let wins = NSApp.windows.filter { $0.isVisible && $0.contentView != nil }
        func find(_ v: NSView) -> ComposerField.TextView? { (v as? ComposerField.TextView) ?? v.subviews.lazy.compactMap(find).first }
        return (wins.filter(\.isKeyWindow) + wins.filter { !$0.isKeyWindow }).lazy.compactMap { $0.contentView.flatMap(find) }.first
    }

    /// The scroll view with the most to scroll through in the visible windows.
    private static func longestScroll() -> NSScrollView? {
        func all(_ v: NSView) -> [NSScrollView] { ((v as? NSScrollView).map { [$0] } ?? []) + v.subviews.flatMap(all) }
        let views = NSApp.windows.filter(\.isVisible).compactMap(\.contentView).flatMap(all)
        return views.max { ($0.documentView?.frame.height ?? 0) < ($1.documentView?.frame.height ?? 0) }
    }

    /// A view's own drawing laid on the window background of its appearance. A popover's (and a
    /// sidebar's) material is the window server's, so cacheDisplay leaves it transparent: the
    /// popover's text, white in dark mode, then shows on whatever the picture is viewed on.
    private static func opaque(_ rep: NSBitmapImageRep, as appearance: NSAppearance) -> NSBitmapImageRep {
        guard let image = rep.cgImage, let space = CGColorSpace(name: CGColorSpace.sRGB),
              let ctx = CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 0,
                                  space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return rep }
        let all = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        var ground = CGColor.white
        appearance.performAsCurrentDrawingAppearance { ground = NSColor.windowBackgroundColor.cgColor }
        ctx.setFillColor(ground)
        ctx.fill(all)
        ctx.draw(image, in: all)
        return ctx.makeImage().map(NSBitmapImageRep.init(cgImage:)) ?? rep
    }

    /// A picture of one flat colour: what the window server returns when it may not show the window.
    private static func blank(_ cg: CGImage) -> Bool {
        let rep = NSBitmapImageRep(cgImage: cg)
        guard rep.pixelsWide > 0, rep.pixelsHigh > 0, let first = rep.colorAt(x: 0, y: 0) else { return true }
        for y in stride(from: 0, to: rep.pixelsHigh, by: max(1, rep.pixelsHigh / 40)) {
            for x in stride(from: 0, to: rep.pixelsWide, by: max(1, rep.pixelsWide / 40)) where rep.colorAt(x: x, y: y) != first { return false }
        }
        return true
    }

    /// CGWindowListCreateImage, looked up at run time: it is deprecated, and this development aid
    /// should not tie the build to an SDK that still declares it.
    private static func windowImage(_ number: Int) -> CGImage? {
        typealias Capture = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
        // Window numbers are Ints but the API takes a UInt32; a menu bar or status window can be
        // outside that range, and the conversion must not trap the app.
        guard let id = UInt32(exactly: number),
              let sym = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage") else { return nil }
        let capture = unsafeBitCast(sym, to: Capture.self)
        // .optionIncludingWindow = 1 << 3; .boundsIgnoreFraming = 1 << 0, .bestResolution = 1 << 3
        return capture(.null, 1 << 3, id, (1 << 0) | (1 << 3))?.takeRetainedValue()
    }
}

/// Where a conversation's rows are within its visible area (0 to `height`), for `state`
/// (`conversation`): a test checks
/// that rows do not overlap and that the newest one is in view. Measured only while a test drives
/// the app.
@MainActor
enum ChatProbe {
    static var rows: [Int: CGRect] = [:]
    static var visible: CGRect = .zero
    static var content: CGFloat = 0
    static var following = true
    /// Where the view was each time it moved or the content changed size, oldest first, with the
    /// time (ms), the content's height and whether it was following: a view that bounces while it
    /// follows a reply that only grows shows here as an offset that goes back up.
    static var trail: [(at: Double, offset: CGFloat, content: CGFloat, following: Bool)] = []

    /// Rows in the conversation's order (`order`; a row's id is its first event's sequence number,
    /// negative for a turn's own rows). Every row built reports where it is; rows taken out of the
    /// conversation's window drop out.
    static var json: JSON {
        let built = rows.sorted { (order[$0.key] ?? 0) < (order[$1.key] ?? 0) }
        let trail = JSON.array(trail.map { JSON.array([JSON(Int($0.at)), JSON(Int($0.offset.rounded())), JSON(Int($0.content.rounded())), .bool($0.following)]) })
        return ["following": .bool(following), "content": JSON(Int(content.rounded())), "trail": trail,
                "offset": JSON(Int(visible.minY.rounded())), "height": JSON(Int(visible.height.rounded())),
                "rows": JSON.array(built.map { ["id": JSON($0.key), "top": JSON(Int($0.value.minY.rounded())), "bottom": JSON(Int($0.value.maxY.rounded()))] })]
    }

    /// Each row's place in the conversation, top first.
    static var order: [Int: Int] = [:]

    struct Row: ViewModifier {
        let id: Int
        /// Its place in the conversation: ids are not in order (a turn's own rows have negative ones).
        let order: Int
        func body(content: Content) -> some View {
            if Snapshots.active {
                content
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .scrollView) } action: { ChatProbe.rows[id] = $0; ChatProbe.order[id] = order }
                    .onDisappear { ChatProbe.rows[id] = nil }
            } else {
                content
            }
        }
    }

    struct Scroll: ViewModifier {
        let following: Bool
        func body(content: Content) -> some View {
            if Snapshots.active {
                content
                    .onScrollGeometryChange(for: CGRect.self) { g in CGRect(x: 0, y: g.contentOffset.y, width: g.contentSize.height, height: g.visibleRect.height) } action: { _, r in
                        ChatProbe.visible = CGRect(x: 0, y: r.minY, width: 0, height: r.height)
                        ChatProbe.content = r.width
                        ChatProbe.trail.append((L.nowMs(), r.minY, r.width, ChatProbe.following))
                        if ChatProbe.trail.count > 600 { ChatProbe.trail.removeFirst(ChatProbe.trail.count - 600) }
                    }
                    .onChange(of: following, initial: true) { ChatProbe.following = following }
            } else {
                content
            }
        }
    }
}
