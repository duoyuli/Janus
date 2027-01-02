import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusSession
import JanusSettings
import JanusShell
import JanusSolos
import JanusState
import JanusWire
import SwiftUI

/// Development aid: with `JANUS_SNAPSHOT_DIR` set, the app reads one command per line from
/// `<dir>/cmd` and saves pictures of its own window, so screens can be checked without screen
/// recording rights.
///
///     open start | open start:loose | open start:<project> | open inbox | open steward | open project:<id> | open loops:<project> | open memory:<project> | open run:<id> | open solo:<id> | open settings:<tab> (library:skill|library:mcp for the library's tabs, presets for the team presets; updates|host-env|wechat for a section of a pane) | page talk|changes|plan|files|audit|subtask:<id>|member:<id>|work:<id>|replay:<n> | work talk|changes|plan|files|text <text>|return (the piece of work handed out in the panel: its tab, its composer) | audit all|subtasks|critiques|messages|outputs|decisions|progress (the audit log's filter)
///     start-project <id>|loose | start-who <who, as JSON> | start-control <id> <value> | start-carry on|off | start-swap <agent> <instead>|own | start-text <text> | start-go (the start page) | try-chat <employee>
///     sidebar open|closed | sidebar group project|state | sidebar fold <group> | sidebar under <record> (the work it handed out) | sidebar all <project>|loose|leftovers | sidebar leftovers open|closed (what removed projects left)
///     new-project | project <id> | shared-context <id> [text] (`\n` a new line in it) | preset <id>|new (their sheets) | project-switch <project> aboutYou|readCommits on|off
///     loop <id> (its project's page, on it) | loop-new <project> | loop-edit <id> | host-hide <path> on|off | host-defaults | host-try <command>
///     memory <id> (its sheet) | memory-filter all|attention|<kind> [words] | consolidate <project>
///     employee <id> | employee-history | employee-version <n>|list | employee-restore <n> (the history of the one shown) | agent-edit <id>|new | mcp-edit new|<name>|recommended:<id> [json] | close-sheet (done once no sheet is left) | doc <path> | size <w>x<h> | bottom-edge <up by> | shot <name>
///     fold review|<subtask>|row:<id> [open|closed]
///     snooze <entry key> (its 「1 小时后」) | wake <entry key> (its 「现在处理」) | ignore <entry key> | close-window | state <name> (writes <name>.json: inbox and Dock state)
///     guide | guide-close | get-started open|close | get-started take agent|project|task|result (「开始使用 Janus」: as Help, its close button and a step's row do)
///     delete-project <id> | delete-leftovers (删除项目… and 全部删除…, asked first) | answer yes|no (what every such question, and one before a digital employee or a preset is deleted, gets from now on, no at first; the last one, since then, is `asked`) | shot-asked <name> (the last question)
///     delete-run <id> (删除任务… past its warning, as if 「不再提醒」 had been ticked for this one)
///     back | forward (the toolbar's arrows, ⌘[ and ⌘]) | shot-frame <name> (the main window with its title bar and toolbar, and the popover open over it)
///     reload (settings, library and runs read again) | swipe <dy> | wheel <notches> (a trackpad swipe or a mouse wheel on the conversation, up when positive)
///     smooth <name> swipe <x,y>|resize|do <command> (how smooth it is: Snapshots+Smooth.swift)
///     appearance light|dark|system | review [subtask] | window <title prefix> (which window `shot` and `smooth` take)
///     inbox-act <entry key>:<action> (clicks a quick answer of that inbox entry, actions from 0) | density detail|summary | draft subtask:<id>|member:<id> <text> | janus-panel subtask:<id>|member:<id> mcp|skills|closed
///     card-pick <key> <option> | card-note <key> <text> | card-field <key> <field> <JSON> | card-send <key> [decline|cancel] (a waiting card of the open run)
///     unattach <id> (an image about to be sent, as its ×) | large-image open served:<url>|attachment:<id> | large-image close | large-image in|out|fit|toggle (a picture shown large: a click on its thumbnail, Esc, ⌘+ ⌘- ⌘0, a double-click)
///     send-key commandReturn|return | letters <text> (typed in the composer, or else the text box, that has the cursor) | press return|shift-return|command-return|escape|tab|up|down|left|right (into the first composer) | press-sheet escape (into the open sheet, as its Cancel or Close takes it) | update-channel stable|rc | auto-update on|off | check-updates (「检查更新…」 in the menus)
///     launch-at-login on|off (Settings › 通用 › 开机时打开, kept in memory while a test drives the app)
///     feedback (Settings › 通用 › 反馈问题) | feedback-send <text> (as its button sends it, with version and system info)
///     runtime-menu <id> install|use|reinstall (the first such entry of that runtime's 「版本」 menu)
///     agent-login <id> | agent-login-cancel <id> (「登录 …」 and 「取消登录」 of that agent's card)
///     agent-setup home|settings (「让 Agent 来配置」's popover there; no place closes it)
///     artifact-open [version] (the first artifact card in the open run's lead conversation, as its 「打开」 opens its newest version in the browser; the card of that version when given)
///     artifact-links [version] (the links for other devices of that card, as its phone button shows them) | artifact-link-copy <n> (「复制链接」 of the nth, from 0)
///     report-open [issues] (the first page on the open run's delivery card, or the one that lists what is unresolved, as its 「打开」 opens it in the browser)
///     click <label> (a button on screen that is probed) | click-at <x,y> | double-click-at <x,y> | shift-click-at <x,y> | right-click <x,y> [item] (the mouse at a place in the main window, from its right and bottom edges when negative; a right click lists the menu that opens as `rightClicked`, and runs `item`) | point-at <x,y>|row:<id> (the pointer resting there, or on that row of the conversation)
///     drag <x,y> <x,y>… [held] (the mouse pressed at the first, over the others, let go at the last) | release <x,y> (of one held) | key option-up|option-down|up|escape|command-a|command-z|command-shift-z (in the main window, no text having the cursor)
///     row-menu employee:<id>|preset:<id> [item] (the menu of a row in Settings › 团队: listed as `rightClicked`, and `item` run)
///     menu-bar [item] (the menu under the icon in the menu bar, made as when it opens: listed as `rightClicked`, and `item` run)
///     tour | tour-next | tour-click | tour-end [setup] | tour-mark | tour-seal | tour-save (the demonstration: Snapshots+Tour.swift)
@MainActor
package final class Snapshots {
    /// Where the commands come from and the pictures and states go (`JANUS_SNAPSHOT_DIR`).
    let dir: String
    /// Out of the person's way (`QuietWindows`): unless `JANUS_E2E_VISIBLE` is set.
    package let quiet: Bool
    /// What the app would have done outside its windows (`SystemEffects`).
    package let effects: DriverEffects
    /// What the views say of where things are and what a click runs (`Probes`).
    package let probes: DriverProbes
    /// What the app told the person, for longer than it shows.
    let notices = NoticeLog()
    /// What the app reads, for `just tour` (`ResponseTap`).
    package let recorder = TourRecorder()

    /// The driver when a test drives the app (`JANUS_SNAPSHOT_DIR` set in `env`); nil otherwise.
    package init?(_ env: [String: String]) {
        guard let dir = env["JANUS_SNAPSHOT_DIR"], !dir.isEmpty else { return nil }
        self.dir = dir
        quiet = env["JANUS_E2E_VISIBLE"].map(\.isEmpty) ?? true
        probes = DriverProbes(places: env["JANUS_E2E_SMOOTH"].map(\.isEmpty) ?? true)
        effects = DriverEffects(quiet: quiet, updates: env["JANUS_E2E_UPDATES"])
    }

    /// The proposal whose card in run `r` is still open, as a click on that card names it.
    private func openProposal(_ r: RecordModel) -> Int? {
        r.shown.lines.values.lazy.compactMap { line -> Int? in
            if case .proposal(let p) = line, p.state == .open { return p.proposal }
            return nil
        }.first
    }

    /// Windows with a sheet on them, as AppKit has it: a sheet still closing is counted.
    var sheets: Int { NSApp.windows.filter { $0.attachedSheet != nil }.count }

    /// Janus's item in the menu bar, of an app that is shown (`JANUS_E2E_VISIBLE`); a quiet one has none.
    package weak var menuBar: NSStatusItem?

    /// The menu the last `right-click` opened, by its items' titles.
    var rightClicked: [String] = []

    /// The window `shot` pictures when set: the first visible one whose title starts with it.
    var target: String?

    /// Reads `<dir>/cmd` every tenth of a second and runs its lines, in order.
    package func start(_ model: AppModel) {
        let cmd = URL(fileURLWithPath: dir).appendingPathComponent("cmd")
        Task { @MainActor in
            while true {
                try? await Task.sleep(nanoseconds: 100_000_000)
                guard let text = try? String(contentsOf: cmd, encoding: .utf8), !text.isEmpty else { continue }
                try? "".write(to: cmd, atomically: true, encoding: .utf8)
                let lines = text.split(separator: "\n").map(String.init)
                if let store = model.stores?.root { notices.begin(on: store) }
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
    func settle(after line: String, before next: String?) -> UInt64 {
        guard let next, !line.hasPrefix("state") else { return 0 }
        return next.hasPrefix("shot") ? 900_000_000 : 200_000_000
    }

    /// Which start page the app shows, for a test.
    private func phaseName(_ p: Backend.Phase) -> String {
        switch p {
        case .starting: "starting"
        case .ready: "ready"
        case .failed: "failed"
        case .stale: "stale"
        case .held: "held"
        }
    }

    private func run(_ line: String, model: AppModel, dir: String) async {
        let parts = line.split(separator: " ", maxSplits: 1).map(String.init)
        guard parts.count >= 1 else { return }
        guard let stores = model.stores else {
            // Not connected to a server yet (an app still starting its own): only `state` answers,
            // with the start page's phase, so a test waiting for the connection keeps asking instead
            // of waiting on a batch that nothing answers; `stop-running` is that page's button.
            if parts[0] == "stop-running" { await model.stopRunningAndStart() }
            if parts[0] == "state" {
                let j: JSON = ["agents": .null, "backend": JSON(phaseName(model.backend.phase))]
                try? j.data(pretty: true).write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(parts.count > 1 ? parts[1] : "state").json"))
            }
            return
        }
        let store = stores.root
        let steward = stores.steward
        let start = stores.start
        let side = stores.sidebar
        let loops = stores.loops
        let memory = stores.memory
        let library = stores.library
        let hostEnv = stores.hostEnv
        let agents = stores.agents
        let arg = parts.count > 1 ? parts[1] : ""
        let kv = arg.split(separator: ":", maxSplits: 1).map(String.init)
        switch parts[0] {
        case "open":
            switch kv.first {
            case "run": store.open(.run(kv.last ?? ""))
            case "solo": store.open(.solo(kv.last ?? ""))
            case "inbox": store.open(.inbox)
            case "steward": store.open(.steward)
            case "start": store.open(.start(kv.count < 2 ? .anywhere : kv[1] == "loose" ? .loose : .project(kv[1])))
            case "project": store.open(.project(kv.last ?? ""))
            case "loops": store.open(.loops(kv.last ?? ""))
            case "memory": store.open(.memory(kv.last ?? ""))
            case "settings":
                // A pane (`settings:steward`), or a section of one (`settings:updates`, `settings:feedback`, `settings:host-env`,
                // `settings:channels`, `settings:privacy`).
                switch kv.last {
                case "host-env": store.openSettings(.hostEnv)
                case "presets": store.openPresets()
                case let section? where SettingsSection(rawValue: section) != nil: store.openSettings(SettingsSection(rawValue: section)!)
                // The library's tabs: `library:skill`, `library:mcp`.
                case let tab? where tab.hasPrefix("library:"):
                    store.openLibrary(AppStore.LibraryKind(rawValue: String(tab.dropFirst("library:".count))) ?? .skill)
                default: store.openSettings(AppStore.SettingsTab(rawValue: kv.last ?? "") ?? .agents)
                }
            default: break
            }
        // What the open record's page shows beside the conversation (`page subtask:T1`, `member:lead`,
        // `changes`, `plan`, `files`, `audit`, `subagent:<id>`), given the page or put back (`full`), the timeline folded or open (`timeline`), an earlier moment of it (`replay:3`), or the
        // conversation alone, as it is now (`page talk`).
        case "page":
            guard let r = store.run else { return }
            switch kv.first {
            case "subtask": r.panel = .subtask(kv.last ?? "")
            case "member": r.panel = .member(kv.last ?? "")
            case "changes": r.panel = .changes
            case "plan": r.panel = .plan
            case "files": r.panel = .files
            case "audit": r.panel = .audit
            case "work": r.panel = .work(kv.last ?? "")
            case "subagent":
                let named = r.shown.lines.values.lazy.compactMap { if case .subagent(let a) = $0, a.id == kv.last { a } else { nil } }.first
                if let named { r.openSubagent(named) }
            case "full": r.panelFull.toggle()
            case "timeline": UserDefaults.janus.set(!UserDefaults.janus.bool(forKey: "janus.timelineFolded"), forKey: "janus.timelineFolded")
            case "replay": r.replay = Int(kv.last ?? "") ?? 1; r.panel = nil
            default: r.panel = nil; r.replay = nil
            }
        case "work":
            guard let work = store.run?.work else { return }
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            switch p.first {
            case "changes": work.panel = .changes
            case "plan": work.panel = .plan
            case "files": work.panel = .files
            case "return":
                if let field = composer(last: true) { press("\r", 36, in: field) }
            case "text": work.sessionDrafts[.member("lead")] = p.count > 1 ? p[1] : ""
            default: work.panel = nil
            }
        // The audit log's filter by kind of event (`audit decisions`), as its menu sets it.
        case "audit": store.run?.auditCat = arg.isEmpty ? "all" : arg
        // The goal's sheet (`goal`), and a new goal sent from it (`goal 只加除法`).
        case "goal":
            guard let r = store.run else { return }
            if arg.isEmpty { store.show(.goal(r)) } else { await r.act(.goal(arg)) }
        // What the bar of the open record opens: bringing people in or changing them (`crew`), and
        // putting a temporary chat into a project (`move`); again closes it.
        case "crew": store.run?.crewOpen.toggle()
        case "move": store.run?.movingOpen.toggle()
        // To the next thing that waits on the person, as the bar's status goes there.
        case "mention": store.run?.nextMention()
        // Open or close the page's folded parts (`fold review open|closed`),
        // or a row of the conversation on screen by its id (`fold row:-25 open`), which a picture
        // alone cannot reach.
        case "fold":
            guard let r = store.run else { return }
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            let open = p.count < 2 || p[1] != "closed"
            switch p.first {
            case "review": r.reviewOpen = open
            case let id? where id.hasPrefix("row:"):
                if let row = Int(id.dropFirst(4)) { r.sessionOpen[r.shownSessions.last!, default: [:]][row] = open }
            default: break
            }
        case "smooth": await smooth(arg) { await run($0, model: model, dir: dir) }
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
        // The start page as the person uses it: the project (`loose` for none), who does it (as
        // `/api/start` takes it: `{"agent":"cx"}`, `{"preset":"p1"}`, `{"team":{…}}`), a control to
        // start with, whether what was not committed comes along, who stands in for an Agent out of
        // quota (`own` keeps it), what is written, and 「开始」; and 「试聊」 beside a digital employee.
        case "start-project": start.pick(project: arg == "loose" ? nil : arg)
        case "start-who": if let who = (try? JSON.parse(Data(arg.utf8))).flatMap(Who.init) { start.pick(who) }
        case "start-control":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if p.count == 2 { start.controls[p[0]] = p[1] }
        case "start-carry": start.carry = arg != "off"
        case "start-swap":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 2 { start.swap = (start.swap ?? start.draft?.swap ?? [:]).merging([p[0]: p[1]]) { $1 }.filter { $0.value != "own" } }
        case "start-text": start.text = arg
        case "start-go": await start.start()
        case "try-chat": await start.chat(with: .employee(arg))
        // The sidebar as the person keeps it: open or not, how wide, grouped by project or by state, a group
        // folded (or unfolded), everything of a group listed.
        case "sidebar":
            let p = arg.split(separator: " ").map(String.init)
            switch p.first {
            case "group": side.grouping = SidebarModel.Grouping(rawValue: p.last ?? "") ?? .project
            case "fold": side.fold(p.last ?? "")
            case "under": side.unfold(p.last ?? "")
            case "width": side.resize(to: CGFloat(Double(p.last ?? "") ?? 0))
            case "all": await side.showAll(p.last == "loose" ? .loose : p.last == "leftovers" ? .leftovers : .project(p.last ?? ""))
            case "leftovers": side.leftoversOpen = p.last == "open"
            default: side.open = arg != "closed"
            }
        case "steward-draft": steward.stewardDraft = arg
        // Read settings, the library and the run list again, as a fresh launch would: what a test
        // wrote through the API (instead of the app's own editors) shows up.
        case "reload":
            await store.loadSetup(); await library.loadLibrary(); await loops.loadLoops(); await store.loadRuns(); await store.loadRuntimes(quiet: true)
        // A digital employee where it is edited: its own page of the settings, or the sheet for a
        // new one. Done once its form is on screen, so the next command finds it.
        case "employee":
            if arg == "new" { store.newEmployee() } else if let employee = store.employee(arg) { store.editEmployee(employee.json) }
            let wanted = arg == "new" ? "" : arg, end = Date().addingTimeInterval(5)
            while agents.employeeEdit?.id != wanted, Date() < end { try? await Task.sleep(nanoseconds: 20_000_000) }
        // The history of the one on screen, which shows in place of its form: `employee-history` shows
        // the list, `employee-version <n>` opens a version (`list` goes back), `employee-restore <n>`
        // puts it back and is done once the form is there again.
        case "employee-history":
            if let id = agents.employeeEdit?.id { await agents.showEmployeeHistory(id) }
        case "employee-version":
            if let id = store.settingsEmployee { await agents.openEmployeeVersion(id, Int(arg)) }
        case "employee-restore":
            if let id = store.settingsEmployee, let version = Int(arg) {
                await agents.restoreEmployee(id, version: version)
                let end = Date().addingTimeInterval(5)
                while agents.employeeEdit?.id != id, Date() < end { try? await Task.sleep(nanoseconds: 20_000_000) }
            }
        // The sheets of a project and of a preset.
        case "new-project": store.show(.newProject)
        case "project": if let p = store.project(arg) { store.show(.project(p)) }
        case "preset":
            if let p = store.preset(arg) { store.show(.preset(PresetDraft(p))) }
            else { store.show(.preset(PresetDraft(crew: Crew(lead: nil, seats: [])))) }
        // 本机环境 as the person changes it: `host-hide <path> on|off`, `host-defaults`, `host-try <command>`.
        case "host-hide":
            let p = arg.split(separator: " ").map(String.init)
            if hostEnv.hostEnv.value == nil { await hostEnv.loadHostEnv() }
            if let path = p.first { await hostEnv.hideFromAgents(HostEnv.with(hostEnv.hostHidden, path, hide: p.last == "on")) }
        case "host-defaults": await hostEnv.hideFromAgents(nil)
        case "host-try": _ = await hostEnv.tryOnHost(arg)
        // The shared context in its sheet: `shared-context <project> [text]`, `\n` in it a new line,
        // written there as the person would.
        case "shared-context":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if p.count == 2 { store.show(.sharedContext(SharedContextDraft(project: p[0], text: p[1].replacingOccurrences(of: "\\n", with: "\n")))) }
            else { await store.editSharedContext(of: arg) }
        // A project's switch, as the person flips it in its settings.
        case "project-switch":
            let p = arg.split(separator: " ").map(String.init)
            if p.count == 3 { await store.change(project: p[0]) { $0[p[1]] = .bool(p[2] == "on") } }
        // A Loop on its project's page, the form for a new one in project `arg`, and the form of one.
        case "loop": if let l = loops.loops.first(where: { $0["id"].str == arg }) { loops.open(l) }
        case "loop-new": loops.newLoop(in: arg)
        case "loop-edit": loops.editingLoop = loops.loops.first { $0["id"].str == arg }
        // One memory of a project, in its sheet: `memory <id>` (its page must have shown).
        case "memory": memory.editingMemory = memory.memories.values.flatMap { $0["memories"].array }.first { $0["id"].str == arg }
        // Which memories the page lists: `memory-filter all|attention|<kind> [words]`.
        case "memory-filter":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            memory.filter = MemoryFilter(part: p.first == "attention" ? .attention : p.first.flatMap { $0 == "all" ? nil : .kind($0) } ?? .all, query: p.count > 1 ? p[1] : "")
        // Consolidate a project's memory now, as the button on its page does.
        case "consolidate": await memory.consolidate(arg)
        // The library's MCP editor: `mcp-edit new|<name>|recommended:<id> [json]`.
        case "mcp-edit":
            let p = arg.split(separator: " ").map(String.init)
            store.openLibrary(.mcp)
            if let first = p.first, first.hasPrefix("recommended:") {
                await library.addRecommended(.mcp, String(first.dropFirst("recommended:".count)))
            } else {
                await library.editMcp(library.libraryResources.first { AppStore.LibraryKind.of($0) == .mcp && $0["name"].str == p.first }, json: p.last == "json")
            }
        // The agent editor: `agent-edit <id>` or `agent-edit new [kind auth [template]]`.
        case "agent-edit":
            let args = arg.split(separator: " ").map(String.init)
            if args.first == "new" {
                store.editAgent(.new(kind: args.dropFirst().first ?? "codex", auth: args.dropFirst(2).first, template: args.dropFirst(3).first == "template"))
            } else { store.editAgent(.existing(arg)) }
        // A digital employee's picture from an image file, cropped and saved the way the editor
        // does: `avatar <employee> <path>`.
        case "avatar":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if p.count == 2 {
                if let image = try? Data(contentsOf: URL(fileURLWithPath: p[1])) { try? await agents.setAvatar(p[0], image: image) }
            }
        // The open chat's proposal of digital employees, driven as the person does:
        // `proposal-open` opens the sheet, `proposal-edit <n>` clicks employee n on the card (the
        // sheet opens on it, being changed), `proposal-set <n> name|desc|group|prompt <text>`
        // types into its field, `proposal-revert <n>` drops the change, `proposal-toggle <n>`
        // ticks or unticks one, `proposal-agent <id>` picks the agent, `proposal-create` creates
        // the ticked ones, `proposal-decline` declines the card still open.
        case "artifact-open", "artifact-links":
            guard let r = store.run else { break }
            let cards = SessionCard.rows(run: r, st: r.shown, info: r.shown.session(.member("lead")), target: .member("lead")).compactMap { row -> ArtifactLine? in
                guard case .item(let e, _) = row, case .artifact(let a)? = r.shown.lines[e.seq] else { return nil }
                return a
            }
            guard let card = cards.first(where: { arg.isEmpty || String($0.version) == arg }) else { break }
            if parts[0] == "artifact-links" {
                await store.showLinks(run: r.id, owner: r.owner, artifact: card.artifact, card: ArtifactCard.name(card))
            } else {
                await store.openArtifact(run: r.id, owner: r.owner, artifact: card.artifact)
            }
        case "artifact-link-copy":
            if let list = store.artifactLinks?.list, let n = Int(arg), list.indices.contains(n) { store.copy(list[n]) }
        case "report-open":
            if let r = store.run, let report = arg == "issues" ? r.state.page.issuesPage : r.state.page.reports.first {
                await store.openArtifact(run: r.id, owner: r.owner, artifact: report.artifact)
            }
        case "proposal-open": if let r = store.run, let open = openProposal(r) { await store.openProposal(r, open) }
        case "proposal-edit": if let r = store.run, let open = openProposal(r) { await store.openProposal(r, open, edit: arg) }
        case "proposal-set":
            let p = arg.split(separator: " ", maxSplits: 2).map(String.init)
            let keys: [String: WritableKeyPath<EmployeeDraft, String>] = ["name": \.name, "duty": \.duty, "group": \.group, "prompt": \.prompt]
            if p.count == 3, let key = keys[p[1]] {
                if store.proposalSheet?.edits[p[0]] == nil, let proposed = store.proposalSheet?.employees.first(where: { $0.n == p[0] }) { store.proposalSheet?.edits[p[0]] = proposed.draft }
                store.proposalSheet?.edits[p[0]]?[keyPath: key] = p[2]
            }
        case "proposal-revert": store.proposalSheet?.edits[arg] = nil
        case "proposal-toggle":
            if store.proposalSheet?.picked.contains(arg) == true { store.proposalSheet?.picked.remove(arg) } else { store.proposalSheet?.picked.insert(arg) }
        case "proposal-agent": store.proposalSheet?.agent = arg
        case "proposal-create": await store.createProposed()
        // The created card's 「加进刚才的队伍，接着开始」, where the chat was opened from the start page.
        case "proposal-join":
            if let r = store.run, let start = store.startsWork, start.recruits(r.id) {
                for case .proposal(let p) in r.shown.lines.values where !p.created.isEmpty { start.join(p.created.map(\.id)) }
            }
        case "proposal-decline": if let r = store.run, let open = openProposal(r) { await store.declineProposal(r, proposal: open) }
        // A group's menu: `group-bind <group>|<agent>`, `group-rename <from>|<to>`.
        case "group-bind":
            let p = arg.components(separatedBy: "|")
            if p.count == 2 { await agents.bindEmployeeGroup(p[0], agent: p[1]) }
        case "group-rename":
            let p = arg.components(separatedBy: "|")
            if p.count == 2 { await agents.renameEmployeeGroup(p[0], to: p[1]) }
        // A run's or a chat's right click › 重命名, as the person edits the title in place: `rename <id>`
        // opens the field, `rename <id>|<title>` keeps what was typed as ↩ does.
        case "rename":
            let p = arg.components(separatedBy: "|")
            store.renaming = .init(p[0], in: .sidebar)
            if p.count == 2 {
                await store.rename(p[0], owner: owner(p[0], store), to: p[1])
            }
        // Settings › 数字员工 › 找招聘顾问….
        case "recruiter-chat": await store.chatWithRecruiter()
        case "close-sheet":
            store.closeSheet(); store.showingSettings = false
            model.permissions.dismissReview()
            // Done once the sheets are off the windows: a window shows one sheet at a time, and the
            // next command (`employee <id>` above all) opened its own while the last one was still
            // closing on a loaded Mac, and it never showed. A sheet whose view went with the
            // settings (the agent editor) closes only once the settings are gone.
            let end = Date().addingTimeInterval(10)
            while sheets > 0, Date() < end { try? await Task.sleep(nanoseconds: 20_000_000) }
        // By key: scenarios side by side share the inbox, so the first entry may be another's.
        case "snooze": await store.inbox.snooze(arg, until: Date().addingTimeInterval(3600), store: store)
        case "wake": await store.inbox.wake(arg, store: store)
        // A project's menu › 删除项目…, and 全部删除… of what removed projects left; each asks first,
        // and gets the answer `answer` gave.
        case "delete-project": if let project = store.project(arg) { _ = await store.delete(project) }
        case "delete-leftovers": await store.deleteLeftovers()
        case "answer": effects.answer = arg == "yes"
        case "shot-asked":
            guard let alert = effects.asked else { return }
            alert.layout()
            guard let v = alert.window.contentView, let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) else { return }
            v.cacheDisplay(in: v.bounds, to: rep)
            try? opaque(rep, as: alert.window.effectiveAppearance).representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(arg).png"))
        case "delete-run":
            // The person who ticked 「不再提醒」 is not asked; the setting is put back after.
            let key = "janus.deleteRunNoConfirm", was = UserDefaults.janus.object(forKey: key)
            UserDefaults.janus.set(true, forKey: key)
            await store.deleteRecord(arg, owner: owner(arg, store), title: arg, project: nil, allowed: .null)
            UserDefaults.janus.set(was, forKey: key)
        case "ignore": await store.inbox.ignore(arg, store: store)
        case "close-window": NSApp.windows.first { $0.isVisible && $0.canBecomeMain }?.close()
        // Every Artifact window closed, so the next shot is of the main window.
        // Janus's time zone as Settings › 通用 chooses it (`time-zone Asia/Tokyo`, `time-zone` for the system's).
        case "time-zone": await store.setTimeZone(arg)
        // The time zone panel opened with something typed in its search (`time-zone-search shang`),
        // or closed (`time-zone-search`).
        case "time-zone-search":
            store.timeZonePick.query = arg
            store.timeZonePick.open = !arg.isEmpty
        // 反馈: open 通用 at it as Help › 反馈问题… does, or send text as its button does (no browser while a test drives).
        case "feedback": store.openSettings(.feedback)
        // The guide as its buttons drive it: opened again from Settings › 通用 (`guide`), closed
        // (`guide-close`), its language switch (`guide-language zh-Hans|en`). Copying is left out:
        // it writes the person's clipboard.
        case "guide": store.replayGuide()
        case "guide-close": store.closeGuide()
        // 「开始使用 Janus」: closed by its own button, brought back as Help does, a step taken (`get-started take project`).
        case "get-started":
            let p = arg.split(separator: " ").map(String.init)
            switch p.first {
            case "close": await store.closeGetStarted()
            case "take": if let go = store.sidebar.getStarted?.steps.first(where: { $0.id == p.last })?.go { store.take(go) }
            default: await store.showGetStarted()
            }
        case "guide-language": if let l = AppLanguage(rawValue: arg) { await store.chooseLanguage(l) }
        // The entry of a runtime's version menu that does this, as clicking it: `runtime-menu claude reinstall`.
        case "runtime-menu":
            let args = arg.split(separator: " ").map(String.init)
            let menu = store.runtimes["runtimes"].array.first { $0["id"].str == args.first }?["line"]["menu"].array ?? []
            if let id = args.first, let item = menu.first(where: { $0["action"].str == args.last }) { await agents.chooseVersion(item, of: id) }
        case "agent-login": await agents.login(arg)
        case "agent-login-cancel": await agents.cancelLogin(arg)
        // 「让 Agent 来配置」 opened where it sits (`agent-setup home|settings`), or closed (`agent-setup`).
        case "agent-setup": agents.agentSetupOpen = AgentSetupPlace(rawValue: arg)
        case "feedback-send": store.sendFeedback(arg)
        // The newest problem shown, or the newest saying what was being done (`problem-close 改时区失败`:
        // another card may have come in after it): reported (GitHub's new-issue page with its logs,
        // kept and not opened) or closed.
        case "problem-report": if let p = store.problems.last(where: { arg.isEmpty || $0.context == arg }) { await store.reportProblem(p) }
        case "problem-close": if let p = store.problems.last(where: { arg.isEmpty || $0.context == arg }) { store.dismissProblem(p.id) }
        case let command where command.hasPrefix("steward-"): await self.steward(command, arg, stores: stores)
        case let command where command == "tour" || command.hasPrefix("tour-"): await tour(command, arg, stores: stores)
        case "back": store.back()
        case "forward": store.goForward()
        // Look at both appearances without changing the system's.
        case "appearance": NSApp.appearance = arg == "light" ? NSAppearance(named: .aqua) : arg == "dark" ? NSAppearance(named: .darkAqua) : nil
        case "state": state(arg, stores: stores, model: model, dir: dir)
        // A document window: the open run's document (`doc <path>`), a file on this Mac as 「打开
        // Markdown 文件…」 opens it (`doc local:<path>`), or that window closed (`doc close:<path>`).
        case "doc":
            if arg.hasPrefix("local:") { DocumentWindow.open(store, path: String(arg.dropFirst(6))) }
            else if arg.hasPrefix("close:") { NSApp.windows.first { $0.representedURL?.path == String(arg.dropFirst(6)) }?.close() }
            else if let run = store.run { DocumentWindow.open(run: run, path: arg, title: (arg as NSString).lastPathComponent) } else { DocumentWindow.open(store, path: arg) }
        case "window": target = arg.isEmpty ? nil : arg
        // The longest scroll view on screen scrolled to its end, as the person scrolls to what is
        // below the fold (the last cards of Settings › 管家).
        case "scroll-end":
            if let v = longestScroll(), let d = v.documentView {
                v.contentView.scroll(to: NSPoint(x: v.contentView.bounds.minX, y: d.isFlipped ? max(0, d.frame.height - v.contentView.bounds.height) : 0))
                v.reflectScrolledClipView(v.contentView)
            }
        // 「显示更早的」 above the conversation on screen: a batch more of its older rows built.
        case "earlier":
            guard let r = store.run else { return }
            let t = r.shownSessions.last!
            let rows = SessionCard.rows(run: r, st: r.shown, info: r.shown.session(t), target: t)
            r.sessionFrom[t] = SessionWindow.earlier(SessionScroll.ids(rows), from: r.sessionFrom[t])
        // The display level, as the conversation's picker sets it: the server lays the open run's
        // conversations out again at it.
        case "density":
            UserDefaults.janus.set(arg, forKey: SessionDensity.key)
            store.run?.sessionOpen = [:]
            store.run?.loadServed()
        // The send key, as Settings › 通用 saves it.
        case "send-key": model.services.sendKey.value = SendKey(rawValue: arg) ?? .standard
        // The login item switch, as Settings › 通用 sets it.
        case "launch-at-login": try? model.services.launchAtLogin.set(arg != "off")
        // The automatic update switch, as Settings › 通用 saves it.
        case "auto-update": model.services.updater.automatic = arg != "off"
        // 「检查更新…」 in the menus; what follows is clicked (`click 重启并更新`).
        case "check-updates": store.checkForUpdates()
        case "update-channel": model.services.updater.channel = Updater.Channel(rawValue: arg) ?? .stable
        // The Skill tab's switch for updating GitHub sources on their own.
        case "sources-auto-update": await library.setAutoUpdateSources(arg != "off")
        // A key press where the cursor is, as typing it does: in the composer that has it, otherwise in
        // the first the person can reach.
        case "press":
            let flags: NSEvent.ModifierFlags = arg == "shift-return" ? .shift : arg == "command-return" ? .command : []
            let keys: [String: (String, UInt16)] = ["escape": ("\u{1b}", 53), "tab": ("\t", 48), "up": ("\u{F700}", 126), "down": ("\u{F701}", 125), "left": ("\u{F702}", 123), "right": ("\u{F703}", 124)]
            let (key, code) = keys[arg] ?? ("\r", 36)
            if let v = focusedComposer() ?? composer() { press(key, code, flags, in: v) }
        // Words typed where the cursor is; nowhere while no composer has it.
        case "letters": (focusedComposer() ?? NSApp.windows.lazy.compactMap { $0.firstResponder as? NSTextView }.first)?.insertText(arg, replacementRange: NSRange(location: NSNotFound, length: 0))
        // Esc in the sheet over the main window: the button that has it as its shortcut runs.
        case "press-sheet":
            if arg == "escape", let sheet = NSApp.windows.lazy.compactMap(\.attachedSheet).first,
               let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: sheet.windowNumber,
                                        context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53) {
                _ = sheet.performKeyEquivalent(with: e)
            }
        // An image about to be sent taken out, as the × on its thumbnail does (the start
        // page's or the steward's composer): `unattach <id>`.
        case "unattach":
            start.images.removeAll { $0.id.uuidString == arg }
            steward.stewardImages.removeAll { $0.id.uuidString == arg }
        // A click on a button, by its accessibility label (`ClickProbe`): a thumbnail, to show its
        // picture large.
        case "click": await probes.click(arg)
        case "click-at": click(at: arg)
        case "double-click-at": click(at: arg, times: 2)
        case "shift-click-at": await shiftClick(at: arg)
        case "drag":
            let p = arg.split(separator: " ").map(String.init)
            await drag(p.filter { $0 != "held" }, held: p.last == "held")
        case "release": release(at: arg)
        case "key": key(arg, dragging: side.drag != nil)
        case "row-menu":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if let whose = p.first { rightClicked = rowMenu(whose, choose: p.count > 1 ? p[1] : nil, store: store, agents: agents) }
        case "menu-bar":
            guard let menu = menuBar?.menu else { rightClicked = []; break }
            menu.delegate?.menuNeedsUpdate?(menu)
            rightClicked = run(menu, arg.isEmpty ? nil : arg)
        case "point-at": point(at: arg)
        case "right-click":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            rightClicked = rightClick(at: p.first ?? "", choose: p.count > 1 ? p[1] : nil)
        // The picture shown large: `large-image close` as Esc closes it; `large-image double-click`
        // in the middle of what shows, and `large-image wheel <notches>` turns the mouse wheel there
        // with ⌘ held (away from the person when positive), as the person does.
        case "large-image":
            if arg == "close" { store.largeImage = nil; break }
            guard let view = ZoomScrollView.shown, let window = view.window else { break }
            let middle = view.convert(NSPoint(x: view.bounds.midX, y: view.bounds.midY), to: nil)
            if arg == "double-click" {
                if let e = NSEvent.mouseEvent(with: .leftMouseDown, location: middle, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber,
                                              context: nil, eventNumber: 0, clickCount: 2, pressure: 1) {
                    view.documentView?.mouseDown(with: e)
                }
            } else if arg.hasPrefix("wheel "), let notches = Int32(arg.dropFirst(6)) {
                // A wheel event made here has no window: its place is on the screen, whose
                // coordinates run down from the top of the main display.
                let screen = window.convertPoint(toScreen: middle)
                for _ in 0..<abs(notches) {
                    guard let cg = CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: notches > 0 ? 1 : -1, wheel2: 0, wheel3: 0) else { break }
                    cg.location = CGPoint(x: screen.x, y: (NSScreen.screens.first?.frame.height ?? 0) - screen.y)
                    cg.flags = .maskCommand
                    if let e = NSEvent(cgEvent: cg) { view.scrollWheel(with: e) }
                }
            }
        // The menu holding a command opened, as the person opens it (`menu-open 放大图片`), and a
        // command chosen from it (`menu 放大图片`). `state`'s `zoomMenu` says whether the 「显示」
        // menu's zoom commands are on, as it showed them when it was last opened.
        case "menu-open": openMenu(of: L.catalogText(arg))
        case "menu":
            let title = L.catalogText(arg)
            openMenu(of: title)
            if let item = menuItem(title), item.isEnabled, let menu = item.menu { menu.performActionForItem(at: menu.index(of: item)) }
        // Type into a session's composer: `draft subtask:<id>|member:<id> <text>`.
        case "draft":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            if let run = store.run, let target = p.first.flatMap(SessionTarget.init(label:)) { run.sessionDrafts[target] = p.count > 1 ? p[1] : "" }
        // What `/janus:mcp` and `/janus:skills` open over a session's composer, as taking one in its
        // suggestions does: `janus-panel subtask:<id>|member:<id> mcp|skills`; `closed`, as a click
        // outside the panel does, is done once its window is gone.
        case "janus-panel":
            let p = arg.split(separator: " ", maxSplits: 1).map(String.init)
            guard let run = store.run, let target = p.first.flatMap(SessionTarget.init(label:)) else { break }
            run.janusPanel[target] = p.count > 1 ? .init(rawValue: p[1]) : nil
            for _ in 0..<40 where run.janusPanel[target] == nil && DriverProbes.popover != nil { try? await Task.sleep(nanoseconds: 50_000_000) }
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
            default: await run.answer(card, action: InputAction(rawValue: rest) ?? .accept)
            }
        // ⌘↩ (`dock-answer primary`) or ⌘⌫ (`dock-answer deny`) from the 「任务」 menu, on the open run.
        case "dock-answer": store.run?.answerDocked(deny: arg == "deny")
        // By the entry's key, not its place: other runs come and go in the inbox meanwhile.
        case "inbox-act":
            if kv.count == 2, let n = Int(kv[1]), let e = store.inbox.pending.first(where: { $0.key == kv[0] }), n < e.actions.count {
                await store.inbox.act(e, e.actions[n], store: store)
            }
        // The review window for a subtask's latest diff, in the open run; of no subtask, for what its panel reviews.
        case "review":
            if let run = store.run, let a = arg.isEmpty ? run.reviewed(run.shown.page.diffs) : run.state.outputs.last(where: { $0.subtask == arg && $0.kind == .subtaskChanges }) {
                DiffWindow.open(run: run, output: a)
            }
        // In the newest review window: search its files by path, or show one file's hunks.
        case "review-search": store.services.windows.reviews.last?.query = arg
        case "review-file": if let r = store.services.windows.reviews.last, let id = Int(arg) { await r.loadFile(id) }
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
        // The main window's bottom edge dragged up by so many points, down when negative.
        case "bottom-edge":
            if let by = Double(arg), let w = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain }) {
                w.setFrame(NSRect(x: w.frame.minX, y: w.frame.minY + by, width: w.frame.width, height: w.frame.height - by), display: true)
            }
        case "shot":
            // A sheet is its own window, and so is an open popover, over the sheet when both are; picture the frontmost one.
            let wins = NSApp.windows.filter { $0.isVisible && $0.contentView != nil }
            let named = target.flatMap { t in wins.first { $0.title.hasPrefix(t) } }
            guard let w = named ?? DriverProbes.popover ?? wins.first(where: { $0.isSheet }) ?? wins.first(where: { $0.isKeyWindow })
                ?? wins.first(where: { $0.canBecomeMain }) ?? wins.first, let v = w.contentView else { return }
            let url = URL(fileURLWithPath: dir).appendingPathComponent("\(arg.isEmpty ? "shot" : arg).png")
            // The window server's picture of our own window is what is really on screen;
            // cacheDisplay is the fallback and loses translucent fills (laid on the window
            // background instead).
            // Without screen recording rights the window server may hand back a blank picture.
            // A quiet test's windows are transparent, and asking the window server could prompt
            // for screen recording: it draws them itself.
            if !quiet, let cg = windowImage(w.windowNumber), !blank(cg) {
                try? NSBitmapImageRep(cgImage: cg).representation(using: .png, properties: [:])?.write(to: url)
            } else if let rep = v.bitmapImageRepForCachingDisplay(in: v.bounds) {
                v.cacheDisplay(in: v.bounds, to: rep)
                try? opaque(rep, as: w.effectiveAppearance).representation(using: .png, properties: [:])?.write(to: url)
            }
        // The main window with its title bar and toolbar (the back and forward arrows), drawn by the
        // app itself, so it needs no screen recording rights.
        case "shot-frame":
            guard let main = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain }), let picture = drawn(main).map({ opaque($0, as: main.effectiveAppearance) }) else { return }
            let url = URL(fileURLWithPath: dir).appendingPathComponent("\(arg.isEmpty ? "frame" : arg).png")
            var all = picture
            if let popover = DriverProbes.popover, let over = drawn(popover) { all = laid(over, at: popover.frame, on: picture, at: main.frame) ?? picture }
            try? all.representation(using: .png, properties: [:])?.write(to: url)
        default: break
        }
    }

    /// Whose record `id` is, as the sidebar lists it.
    private func owner(_ id: String, _ store: AppStore) -> Owner { store.sidebar.rows.first { $0.id == id }?.owner ?? .run }

    /// The first composer of the key window, or of another visible window when the key one has
    /// none: scenarios share the app, and a sheet another one left open (a note, the shared
    /// material) is the key window then.
    /// `last`: the one of the panel, laid out after the conversation beside it.
    private func composer(last: Bool = false) -> ComposerField.TextView? {
        let wins = NSApp.windows.filter { $0.isVisible && $0.contentView != nil }
        func find(_ v: NSView) -> [ComposerField.TextView] { (v as? ComposerField.TextView).map { [$0] } ?? v.subviews.flatMap(find) }
        // One covered by a panel hears no key, so none is pressed in it.
        let found = (wins.filter(\.isKeyWindow) + wins.filter { !$0.isKeyWindow }).lazy.map { ($0.contentView.map(find) ?? []).filter(\.reached) }.first { !$0.isEmpty }
        return last ? found?.last : found?.first
    }

    /// A key press in `field`, through the same handler as typing.
    private func press(_ key: String, _ code: UInt16, _ flags: NSEvent.ModifierFlags = [], in field: ComposerField.TextView) {
        guard let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: field.window?.windowNumber ?? 0,
                                       context: nil, characters: key, charactersIgnoringModifiers: key, isARepeat: false, keyCode: code) else { return }
        field.window?.makeFirstResponder(field)
        // Through the window, so what the field leaves goes on to the page (`onEsc`).
        field.window?.sendEvent(e)
    }

    /// The composer that has the cursor; no window is the key one while another app is in front.
    private func focusedComposer() -> ComposerField.TextView? {
        let wins = NSApp.windows.filter(\.isVisible)
        return (wins.filter(\.isKeyWindow) + wins).lazy.compactMap { $0.firstResponder as? ComposerField.TextView }.first(where: \.reached)
    }

    /// The main menu's item titled `title`, in whichever menu it is.
    func menuItem(_ title: String) -> NSMenuItem? {
        func find(_ menu: NSMenu) -> NSMenuItem? {
            menu.items.lazy.compactMap { $0.title == title ? $0 : $0.submenu.flatMap(find) }.first
        }
        return NSApp.mainMenu.flatMap(find)
    }

    /// What opening the menu that holds `title` does: SwiftUI brings its commands up to date.
    func openMenu(of title: String) {
        guard let menu = menuItem(title)?.menu else { return }
        menu.delegate?.menuNeedsUpdate?(menu)
        menu.update()
    }

    /// The scroll view with the most to scroll through in the visible windows.
    private func longestScroll() -> NSScrollView? {
        func all(_ v: NSView) -> [NSScrollView] { ((v as? NSScrollView).map { [$0] } ?? []) + v.subviews.flatMap(all) }
        let views = NSApp.windows.filter(\.isVisible).compactMap(\.contentView).flatMap(all)
        return views.max { ($0.documentView?.frame.height ?? 0) < ($1.documentView?.frame.height ?? 0) }
    }

    /// A window as the app draws it, frame and all.
    private func drawn(_ window: NSWindow) -> NSBitmapImageRep? {
        guard let frame = window.contentView?.superview ?? window.contentView, let rep = frame.bitmapImageRepForCachingDisplay(in: frame.bounds) else { return nil }
        frame.cacheDisplay(in: frame.bounds, to: rep)
        return rep
    }

    /// One window's picture over another's, each where its window is on the screen, on a picture
    /// large enough for both.
    private func laid(_ over: NSBitmapImageRep, at top: CGRect, on under: NSBitmapImageRep, at bottom: CGRect) -> NSBitmapImageRep? {
        let all = top.union(bottom), scale = CGFloat(under.pixelsWide) / bottom.width
        guard let a = under.cgImage, let b = over.cgImage, let space = CGColorSpace(name: CGColorSpace.sRGB),
              let ctx = CGContext(data: nil, width: Int(all.width * scale), height: Int(all.height * scale), bitsPerComponent: 8, bytesPerRow: 0,
                                  space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        ctx.scaleBy(x: scale, y: scale)
        ctx.translateBy(x: -all.minX, y: -all.minY)
        ctx.draw(a, in: bottom)
        ctx.draw(b, in: top)
        return ctx.makeImage().map(NSBitmapImageRep.init(cgImage:))
    }

    /// A view's own drawing laid on the window background of its appearance. A popover's (and a
    /// sidebar's) material is the window server's, so cacheDisplay leaves it transparent: the
    /// popover's text, white in dark mode, then shows on whatever the picture is viewed on.
    private func opaque(_ rep: NSBitmapImageRep, as appearance: NSAppearance) -> NSBitmapImageRep {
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
    private func blank(_ cg: CGImage) -> Bool {
        let rep = NSBitmapImageRep(cgImage: cg)
        guard rep.pixelsWide > 0, rep.pixelsHigh > 0, let first = rep.colorAt(x: 0, y: 0) else { return true }
        for y in stride(from: 0, to: rep.pixelsHigh, by: max(1, rep.pixelsHigh / 40)) {
            for x in stride(from: 0, to: rep.pixelsWide, by: max(1, rep.pixelsWide / 40)) where rep.colorAt(x: x, y: y) != first { return false }
        }
        return true
    }

    /// CGWindowListCreateImage, looked up at run time: it is deprecated, and this development aid
    /// should not tie the build to an SDK that still declares it.
    private func windowImage(_ number: Int) -> CGImage? {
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
