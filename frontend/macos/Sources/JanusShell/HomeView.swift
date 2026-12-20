import AppKit
import JanusBase
import JanusDesign
import JanusSettings
import JanusSolos
import JanusState
import JanusSteward
import JanusWire
import SwiftUI

/// A team, all of it on one page (the sidebar only lists teams). The goal to start is
/// what the page is for: a wide box right under who the team is, with the keyboard in it.
/// Beside the name, what the team's runs know (the shared context every run is given, the
/// team memory its agents search); under the box, what waits on the person and the run records,
/// with the Loops in a column of their own.
// @project-doc docs/architecture/20261206-macos_screens.md#screens_team_home
package struct HomeView: View {
    let store: AppStore
    let teams: TeamsStore
    let agents: AgentsStore
    let loops: LoopsStore
    let memory: MemoryStore
    let chats: ChatsStore
    let steward: StewardStore
    let team: Team
    @Environment(\.sendKey) private var sendKey
    @Environment(\.openURL) private var openURL

    private let suggestions = [
        (L.text("新功能上线"), L.text("为这个产品规划并上线一个新功能：先确认目标用户和成功标准，写 PRD，实现并测试，准备发布说明")),
        (L.text("竞品与定位"), L.text("调研这个产品的主要竞品和目标用户，整理定位差异和三个最值得做的机会，给出依据")),
        (L.text("发布前检查"), L.text("检查这个产品是否可以发布：核对主要用户流程、已知缺陷、回滚方式和发布说明，给出质量结论")),
    ]

    package var body: some View {
        let members = team.members.map { m in (m, store.employee(m.employee)) }
        let problems = team.problems
        let runs = store.runs(of: team)
        // What waits on the person, the same as the inbox and the count in the sidebar; those runs
        // are listed there only, not again in the run records.
        let waiting = WaitingRow.rows(in: team, store: store, loops: loops)
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                // The team's own problems below say the same, more precisely.
                if problems.isEmpty { GetStartedBar(store: store, agents: agents) }
                // Who the team is, and what its runs know beside it; under it when there is no room.
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .center, spacing: 24) {
                        identity(members).frame(minWidth: 0, idealWidth: 320, maxWidth: .infinity, alignment: .leading)
                        knowledge
                    }
                    VStack(alignment: .leading, spacing: 14) {
                        identity(members)
                        knowledge
                    }
                }
                composer(problems, runs: runs)
                // One line per cause, with the place that fixes it.
                ForEach(problems, id: \.text) { p in
                    Note(text: p.text, tone: .amber) {
                        Button(p.action) { store.openSettings(p.tab) }
                    }
                }
                // The Loops in a column of their own beside what waits and the records; under what
                // waits, above the records (which read on as they scroll), when there is no room.
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .top, spacing: 24) {
                        VStack(alignment: .leading, spacing: 20) {
                            waitingBlock(waiting)
                            TeamHistory(store: store, teams: teams, loops: loops, steward: steward, team: team.id, hiding: Set(waiting.map(\.id)))
                        }
                        .frame(minWidth: 0, idealWidth: 480, maxWidth: .infinity, alignment: .leading)
                        LoopSection(store: store, loops: loops, team: team).frame(width: 270)
                    }
                    VStack(alignment: .leading, spacing: 20) {
                        waitingBlock(waiting)
                        LoopSection(store: store, loops: loops, team: team)
                        TeamHistory(store: store, teams: teams, loops: loops, steward: steward, team: team.id, hiding: Set(waiting.map(\.id)))
                    }
                }
            }
            .padding(24)
            .frame(maxWidth: 960, alignment: .leading)
            .frame(maxWidth: .infinity)
            // Something that comes to wait on the person, or is dealt with, moves in place.
            .animation(Motion.quick, value: waiting.map(\.id))
        }
        .navigationTitle(team.name)
    }

    /// What waits on the person here, the same as the inbox and the count in the sidebar; those
    /// runs are listed here only, not again in the run records.
    @ViewBuilder private func waitingBlock(_ waiting: [WaitingRow]) -> some View {
        if !waiting.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                SectionTitle(title: L.text("待处理"), waiting: store.inbox.waiting(team: team.id))
                WaitingRows(store: store, loops: loops, steward: steward, rows: waiting)
            }
        }
    }

    /// The goal to start: what the page is for, wide, with the keyboard in it as the page opens.
    /// The send button is in the box, at the end of its bar.
    private func composer(_ problems: [(text: String, action: String, tab: AppStore.SettingsTab)], runs: [JSON]) -> some View {
        let empty = teams.goalDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && teams.goalImages.isEmpty
        return VStack(alignment: .leading, spacing: 10) {
            Composer(text: Binding(get: { teams.goalDraft }, set: { teams.goalDraft = $0 }), images: Binding(get: { teams.goalImages }, set: { teams.goalImages = $0 }),
                     placeholder: L.text("想要什么结果？"), disabled: teams.startingRun, minHeight: 110, focusOnAppear: true) { start(problems) } footer: {
                Text(L.text("可以 ⌘V 贴截图")).font(.caption).foregroundStyle(.secondary)
                Spacer()
                Text(verbatim: sendKey.symbol).font(.caption).foregroundStyle(.secondary)
                Button(teams.startingRun ? L.text("正在交给负责人…") : L.text("交给负责人")) { start(problems) }
                    .buttonStyle(.primary)
                    .disabled(!problems.isEmpty || empty || teams.startingRun)
                    .help(!problems.isEmpty ? L.text("还有数字员工不能运行") : empty ? L.text("先写下你想要的结果") : sendKey.symbol)
            }
            // Examples only help before the first run.
            if runs.isEmpty {
                HStack {
                    ForEach(suggestions, id: \.0) { s in
                        Button(s.0) { teams.goalDraft = s.1 }.buttonStyle(.bordered).controlSize(.small).help(s.1)
                    }
                }
            }
        }
    }

    /// The shared context, the team memory and 「关于你」, a tile each: what the team's runs know.
    /// The person writes the first, which every run is given; the agents write the second and
    /// search it when they need it; the third is the person's wiki page, given to every run. Each
    /// says whether there is anything and how it reaches the agents; a click shows it.
    private var knowledge: some View {
        let id = team.id
        let status = Self.knowledge(team, memory: memory)
        return HStack(spacing: 10) {
            KnowledgeTile(symbol: "doc.text", tint: .accent, title: L.text("共享资料"), status: status.sharedContext, way: L.text("每个任务都带上")) { leave in
                sharedContext(team.sharedContext.trimmingCharacters(in: .whitespacesAndNewlines), leave: leave)
            }
            // Open and filtered as the store has it (`memoryPanel`): closing it drops the filter.
            let memoryOpen = Binding(get: { memory.memoryPanel?.team == id },
                                     set: { on in if on { memory.memoryPanel = MemoryPanelPlace(team: id) } else if memory.memoryPanel?.team == id { memory.memoryPanel = nil } })
            KnowledgeTile(symbol: "brain", tint: .memory, title: L.text("团队记忆"), status: status.memory, way: L.text("需要时检索"), open: memoryOpen) { leave in
                MemoryPanel(store: store, memory: memory, team: team, leave: leave)
            }
            KnowledgeTile(symbol: "person.crop.circle", tint: .secondary, title: L.text("关于你"), status: status.aboutYou, way: L.text("每个任务都带上")) { _ in
                aboutYou
            }
        }
        .fixedSize()
        .task(id: id) { await memory.loadMemories(id) }
        // Leaving the page takes the popover with it without closing it through its binding: the
        // store forgets it, so coming back does not open it again by itself.
        .onDisappear { if memory.memoryPanel?.team == id { memory.memoryPanel = nil } }
    }

    /// 「关于你」 in the popover of its tile: how it reaches the team's runs, and the team's own
    /// switch; what goes is the person's wiki page, the switch for every session in the settings.
    // @project-doc docs/domains/20261206-steward_wiki.md#about_you
    private var aboutYou: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text(L.text("关于你")).font(.headline)
                HowItWorks(title: L.text("关于你"), lines: [
                    L.text("Wiki「我」页的「做事的方式」「偏好」两节，每个任务和值班开始时交给负责人和每个协作者；本次目标、共享资料和你这次说的话优先。"),
                    L.text("管家只把你自己说过的话写进这两节；你在 Wiki 里能改能删。"),
                    L.text("任务开始时就固定下来，之后的修改从下一个任务起生效。"),
                    L.text("所有对话和团队的总开关在「设置 › 管家 › 隐私」。"),
                ])
                Spacer()
            }
            TeamSwitch(store: store, team: team, key: "aboutYou", label: L.text("这个团队的任务带上「关于你」"))
        }
    }

    /// What the three tiles say there is: how long the shared context is, how many memories the
    /// team memory holds (or that it is being consolidated), whether the team's runs get 「关于你」.
    package static func knowledge(_ team: Team, memory: MemoryStore) -> (sharedContext: String, memory: String, aboutYou: String) {
        (team.json["sharedContextStatus"].str, memory.memories[team.id]?["status"].str ?? "", team.json["aboutYouStatus"].str)
    }

    /// The team's shared context, in the popover of its tile. It is edited in its own sheet
    /// (`SharedContextEditor`), apart from the team settings.
    private func sharedContext(_ text: String, leave: @escaping () -> Void) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text(L.text("共享资料")).font(.headline)
                HowItWorks(title: L.text("共享资料"), lines: [
                    L.text("你写的，只有你能改；Agent 不能直接写进来。"),
                    L.text("每个任务开始时原样交给负责人和每个协作者，值班开工时也带上；和本次目标冲突时以目标为准。"),
                    L.text("任务开始时就固定下来，之后的修改从下一个任务起生效。"),
                    L.text("负责人交付时会建议值得长期保留的新事实，你点「加入共享资料…」、确认保存后才写入。"),
                ])
                Spacer()
                IconButton(symbol: text.isEmpty ? "plus" : "square.and.pencil",
                           label: text.isEmpty ? L.text("添加共享资料") : L.text("编辑共享资料"),
                           help: L.text("产品定位、目标用户、约定、重要文件位置……每次任务都交给团队，写过的不再重复调研或问你。")) { leave(); store.editingSharedContext = team.json }
            }
            if text.isEmpty {
                Text(L.text("产品定位、目标用户、约定、重要文件位置……每次任务都交给团队，写过的不再重复调研或问你。")).font(.callout).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                ScrollView {
                    Text(text).font(.callout).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(maxHeight: 360)
            }
        }
    }

    /// The name, the folder and the members, one under the other; models, permissions and tools are in the
    /// team settings, reached from the 「团队操作」 menu beside the name (one way in, not two).
    private func identity(_ members: [(Team.Member, Employee?)]) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            PageHeader(title: team.name, subtitle: L.tilde(team.path)) {
                MoreMenu(label: L.text("团队操作")) {
                    Button(L.text("在这里对话")) { chats.chatIn(team.path) }
                    Button(L.text("团队设置…")) { store.editingTeam = team.json }
                    Button(L.text("在 Finder 中显示")) { openURL(URL(fileURLWithPath: team.path)) }
                }
            } actions: {}
            .help(team.path)
            team(members)
        }
    }

    private func team(_ members: [(Team.Member, Employee?)]) -> some View {
        HStack(spacing: 10) {
            HStack(spacing: -4) {
                ForEach(members.indices, id: \.self) { i in
                    let employee = members[i].1
                    Avatar(initials: employee?.initials ?? "?", color: employee?.color ?? "#64748b", size: 22, employee: employee?.id ?? "")
                        .overlay(RoundedRectangle(cornerRadius: Avatar.radius(22)).strokeBorder(Color.page, lineWidth: 1.5))
                        .help(employee?.name ?? L.text("已删除的数字员工"))
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(members.compactMap { $0.1?.name }.joined(separator: L.text("、")))
            Text(verbatim: team.json["teamLine"].str)
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func start(_ problems: [(text: String, action: String, tab: AppStore.SettingsTab)]) {
        let goal = teams.goalDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        let images = teams.goalImages
        guard !goal.isEmpty || !images.isEmpty, problems.isEmpty, !teams.startingRun else { return }
        Task { await teams.createRun(goal: goal, team: team.id, images: images) }
    }
}

/// One of the two things a team's runs know, beside its name: a tinted glyph that tells it
/// from the other, its name, and a line saying whether there is anything and how it reaches the
/// agents. A click shows it in a popover; `content` gets the way to close it before a sheet or a
/// page opens.
struct KnowledgeTile<Content: View>: View {
    let symbol: String
    let tint: Color
    let title: String
    let status: String
    let way: String
    /// Whether the popover is open, when the store keeps it; else the tile keeps it.
    var open: Binding<Bool>?
    @ViewBuilder let content: (_ leave: @escaping () -> Void) -> Content
    @Local private var shown = false
    @Local private var hovered = false

    private var isShown: Binding<Bool> { open ?? $shown }

    var body: some View {
        Button { isShown.wrappedValue.toggle() } label: {
            HStack(spacing: 10) {
                IconTile(symbol: symbol, tint: tint, size: 30)
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).font(.callout.weight(.semibold))
                    Text(verbatim: "\(status) · \(way)").font(.caption).foregroundStyle(.secondary)
                }
            }
            .padding(.leading, 9).padding(.trailing, 14).padding(.vertical, 8)
            .background(tint.opacity(hovered || isShown.wrappedValue ? 0.14 : 0.08), in: RoundedRectangle(cornerRadius: Radius.card))
            .contentShape(RoundedRectangle(cornerRadius: Radius.card))
        }
        .buttonStyle(.plain)
        .onHover { hovered = $0 }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(title)，\(status)，\(way)")
        .accessibilityAddTraits(.isButton)
        .popover(isPresented: isShown, width: Popover.wide) {
            content { isShown.wrappedValue = false }
        }
    }
}

/// Every run record of a team, newest first, read a page at a time as the list scrolls; it
/// follows the run list, which the global stream keeps current. Also the page of a deleted
/// team, whose runs stay.
struct TeamHistory: View {
    let store: AppStore
    let teams: TeamsStore
    let loops: LoopsStore
    let steward: StewardStore
    let team: String
    /// Runs listed elsewhere on the page (those waiting on the person), left out here.
    var hiding: Set<String> = []

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let history = teams.histories[team], !history.runs.isEmpty {
                let shown = history.runs.filter { !hiding.contains($0["id"].str) }
                if !shown.isEmpty {
                    SectionTitle(title: L.text("任务记录"))
                    RunRows(store: store, loops: loops, steward: steward, runs: shown, dated: true) { Task { await history.loadMore() } }
                }
                // Shown at the end while there is more: also reads on when every row of the page
                // read so far is listed elsewhere.
                if history.more, history.problem == nil { ProgressView().controlSize(.small).frame(maxWidth: .infinity).onAppear { Task { await history.loadMore() } } }
            } else {
                // Something on screen before the first read: an empty container is never shown,
                // and its `task` would never run, so the records would never be read.
                Color.clear.frame(height: 0)
            }
            if let history = teams.histories[team], let problem = history.problem {
                ProblemNote(problem: problem, store: store) { await history.retry() }
            }
        }
        .task(id: team) { await teams.loadHistory(team) }
    }
}

/// A team that was deleted but whose runs stay: its name and folder as the runs recorded them,
/// and every one of its run records, to open, review or delete.
struct PastTeamView: View {
    let store: AppStore
    let teams: TeamsStore
    let loops: LoopsStore
    let steward: StewardStore
    let team: JSON

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                PageHeader(title: team["name"].str.isEmpty ? L.text("已删除的团队") : team["name"].str, subtitle: L.tilde(team["path"].str))
                Note(text: L.text("团队已删除。留下的任务记录还能查看、继续对话或删除；想在这里提新目标，新建一个团队。"))
                TeamHistory(store: store, teams: teams, loops: loops, steward: steward, team: team["id"].str)
            }
            .padding(24)
            .frame(maxWidth: 820, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(team["name"].str.isEmpty ? L.text("已删除的团队") : team["name"].str)
    }
}

/// A small tag after the title of a goal a Loop dispatched: which Loop, and (on hover) its key
/// and source; or that the steward passed it on. The goal stays the row's subject; the
/// tag only says where it came from.
struct LoopMark: View {
    let loops: LoopsStore
    let steward: StewardStore
    let run: JSON

    var body: some View {
        if RunOrigin(run["origin"].str) == .steward {
            HStack(spacing: 3) {
                Image(systemName: "sparkles").accessibilityHidden(true)
                Text(verbatim: steward.stewardName).lineLimit(1)
            }
            .font(.caption).foregroundStyle(.secondary)
            .fixedSize()
            .help(L.text("管家转来的：目标里有你的原话"))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(L.text("来自管家"))
        } else if RunOrigin(run["origin"].str) == .loop {
            let name = loops.loops.first { $0["id"] == run["loopId"] }?["title"].string ?? L.text("已删除的值班")
            HStack(spacing: 3) {
                Image(systemName: "clock.arrow.circlepath").accessibilityHidden(true)
                Text(name).lineLimit(1)
            }
            .font(.caption).foregroundStyle(.secondary)
            .fixedSize()
            .help(L.text("来自值班：\(name)") + (run["dispatchKey"].string.map { " · \($0)" } ?? "") + (run["sourceUrl"].string.map { " · \($0)" } ?? ""))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(L.text("来自值班：\(name)"))
        }
    }
}

/// What waits on the person in a team, one row per goal or Loop: a glyph and pill for what it
/// waits on (「等你验收」「等你拍板」「2 件事」…), then what it is; a click opens it, and a goal's
/// right click › 重命名 edits its title in place, as in the history.
struct WaitingRows: View {
    let store: AppStore
    let loops: LoopsStore
    let steward: StewardStore
    let rows: [WaitingRow]

    var body: some View {
        Card(padding: 4) {
            ForEach(rows) { w in
                if w.owner == .run && store.renaming == w.id {
                    RenameField(title: w.title,
                                commit: { title in Task { await store.rename(w.id, owner: w.owner, to: title) } },
                                cancel: { store.renaming = nil })
                        .padding(.horizontal, 6).padding(.vertical, 4)
                } else {
                    Button { store.open(.record(w.id, w.owner)) } label: {
                        HStack(spacing: 8) {
                            Image(systemName: w.symbol).foregroundStyle(w.tone.color).frame(width: 18).accessibilityHidden(true)
                            if w.loop != nil {
                                Text(w.title).lineLimit(1)
                                Text(L.text("值班")).font(.caption).foregroundStyle(.secondary)
                            } else {
                                Text(w.title).lineLimit(1)
                                LoopMark(loops: loops, steward: steward, run: w.run)
                            }
                            Spacer(minLength: 12)
                            Pill(w.label, w.tone)
                        }
                        .padding(.horizontal, 10).padding(.vertical, 8)
                        .contentShape(Rectangle())
                        .hoverable(Radius.control)
                        .help(w.entries.map(\.title).joined(separator: "\n"))
                    }
                    .buttonStyle(.plain)
                    .contextMenu {
                        // A goal's; a Loop's session is called by its Loop, and the row says whose it is.
                        if w.owner == .run { Button(L.text("重命名")) { store.renaming = w.id } }
                    }
                }
                if w != rows.last { Divider() }
            }
        }
    }
}

/// Runs of a team in one card, one row each: its title (marked when a Loop dispatched it), when
/// it started (`dated`), how it stands, a click to open it and a right click to rename (in place)
/// or delete it.
package struct RunRows: View {
    let store: AppStore
    let loops: LoopsStore
    let steward: StewardStore
    let runs: [JSON]
    var dated = false
    /// Called when the last row shows, to read the next page.
    var atEnd: (() -> Void)?

    /// Run `r`'s pill: while something in it waits on the person, what the inbox says of it
    /// (`byRun`), else its own state.
    package static func label(_ r: JSON, store: AppStore) -> (String, Tone) {
        store.inbox.byRun[r["id"].str].map { servedPill($0["label"]) } ?? runLabel(r)
    }

    package var body: some View {
        Card(padding: 4) {
            ForEach(runs, id: \.self) { r in
                let (l, t) = Self.label(r, store: store)
                if store.renaming == r["id"].str {
                    RenameField(title: r["title"].str,
                                commit: { title in Task { await store.rename(r["id"].str, owner: .run, to: title) } },
                                cancel: { store.renaming = nil })
                        .padding(.horizontal, 6).padding(.vertical, 4)
                } else {
                    Button { store.open(.run(r["id"].str)) } label: {
                        HStack(spacing: 8) {
                            Text(r["title"].str).lineLimit(1)
                            LoopMark(loops: loops, steward: steward, run: r)
                            Spacer(minLength: 12)
                            if dated { Text(L.dateTime(r["createdAt"].double ?? 0)).font(.caption).foregroundStyle(.secondary) }
                            Pill(l, t)
                        }
                        .padding(.horizontal, 10).padding(.vertical, 8)
                        .contentShape(Rectangle())
                        .hoverable(Radius.control)
                    }
                    .buttonStyle(.plain)
                    .contextMenu {
                        Button(L.text("重命名")) { store.renaming = r["id"].str }
                        Divider()
                        Button(L.text("删除任务…"), role: .destructive) { Task { await store.deleteRun(r["id"].str) } }
                            .disabled(r["delete"]["ok"].bool != true)
                    }
                    .onAppear { if r == runs.last { atEnd?() } }
                }
                if r != runs.last { Divider() }
            }
        }
    }
}

/// New or existing team: which directory, which employees, who leads. The shared context is
/// edited apart from it (`SharedContextEditor`); saving here keeps what is saved there.
struct TeamEditor: View {
    let store: AppStore
    let teams: TeamsStore
    let original: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var name = ""
    @Local private var path = ""
    @Local private var lead = ""
    @Local private var on: Set<String> = []
    @Local private var clones: [String: Int] = [:]
    @Local private var inspect: JSON?
    @Local private var saving = false

    var body: some View {
        let isNew = original["id"].str.isEmpty
        SheetLayout(title: isNew ? L.text("新建团队") : L.text("团队设置 · \(original["name"].str)")) {
            VStack(alignment: .leading, spacing: 14) {
                FormField(L.text("项目目录")) {
                    HStack {
                        TextField("/path/to/your/repo", text: $path).textFieldStyle(.roundedBorder).font(.system(.body, design: .monospaced))
                        Button(L.text("选择文件夹…")) { pickFolder() }
                    }
                    Text(inspectLine).font(.callout).foregroundStyle(inspect?["exists"].bool == false ? Tone.red.color : .secondary)
                }
                FormField(L.text("名称")) {
                    TextField(L.text("可选，默认用目录名"), text: $name).textFieldStyle(.roundedBorder)
                }
                FormField(label: L.text("启用的数字员工"), accessory: {
                    if store.employeeGroups.count > 1 {
                        Menu(L.text("按分组选…")) {
                            ForEach(store.employeeGroups, id: \.self) { g in Button(AppStore.groupTitle(g)) { useGroup(g) } }
                        }
                        .fixedSize()
                        .help(L.text("只启用这个分组里绑定了 Agent 的数字员工，其中能担任负责人的当负责人"))
                    }
                }) {
                    employees
                }
            }
        } footer: {
            if !isNew { SheetDelete(title: L.text("删除团队…")) { remove() } }
            SheetActions(primary: isNew ? L.text("创建团队") : L.text("保存"), dirty: dirty, busy: saving,
                         disabled: path.trimmingCharacters(in: .whitespaces).isEmpty || inspect?["exists"].bool == false,
                         help: path.trimmingCharacters(in: .whitespaces).isEmpty ? L.text("先选一个目录") : "") { save() }
        }
        .frame(minWidth: 600, idealWidth: 640, minHeight: 440, idealHeight: 640)
        .onAppear(perform: setup)
        .task(id: path, debounce: .milliseconds(250)) {
            // Not `empty ? nil : …`: JSON takes nil literals, so that `nil` would be `JSON.null`.
            if path.trimmingCharacters(in: .whitespaces).isEmpty { inspect = nil } else { inspect = await teams.inspectFolder(path) }
        }
    }

    /// The digital employees to take into the team, by group, each group headed by its name
    /// when there is more than one.
    @ViewBuilder private var employees: some View {
        if store.employees.isEmpty { Note(text: L.text("还没有数字员工，先去「设置 › 数字员工」建一个。")) }
        let ordered = store.employeeSections.flatMap(\.employees)
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(ordered.enumerated()), id: \.element) { i, employee in
                if store.employeeGroups.count > 1, i == 0 || ordered[i - 1].group != employee.group {
                    Text(AppStore.groupTitle(employee.group)).font(.caption.weight(.semibold)).foregroundStyle(.secondary).padding(.top, 10).padding(.bottom, 2)
                }
                let id = employee.id
                let c = store.agent(employee.agent)
                HStack(spacing: 10) {
                    Toggle(L.text("启用 \(employee.name)"), isOn: Binding(get: { on.contains(id) }, set: { v in if v { on.insert(id) } else { on.remove(id); if lead == id { lead = "" } } }))
                        .labelsHidden().disabled(!employee.memberChoice)
                    Avatar(initials: employee.displayInitials, color: employee.color, size: 24, employee: employee.id)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(employee.name).font(.body.weight(.medium))
                        Text(c.map { "\($0["name"].str) · \(employee.modelLine ?? "")" } ?? employee.unavailable ?? "").font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Text(employee.json["permLabel"].str.isEmpty ? "—" : employee.json["permLabel"].str).font(.caption).foregroundStyle(.secondary)
                    let limit = store.cloneLimit(lead: lead == id)
                    if on.contains(id) && limit > 1 {
                        let count = clones[id] ?? 1
                        Stepper(value: Binding(get: { count }, set: { clones[id] = $0 }), in: 1...limit) {
                            Text(verbatim: L.text("\(count) 个分身")).font(.caption).foregroundStyle(.secondary).monospacedDigit()
                        }
                        .controlSize(.small)
                        .help(L.text("分身数：大于 1 时可以同时接多个子任务"))
                    }
                    if employee.json["leadChoice"].bool == true {
                        Button { lead = id } label: {
                            Label(L.text("负责人"), systemImage: lead == id ? "largecircle.fill.circle" : "circle")
                        }
                        .buttonStyle(.borderless)
                        .disabled(!on.contains(id))
                        .help(!on.contains(id) ? L.text("先启用这个数字员工") : L.text("设为负责人"))
                        .accessibilityLabel(L.text("\(employee.name) 担任负责人"))
                        .accessibilityAddTraits(lead == id ? .isSelected : [])
                    }
                }
                .padding(.vertical, 7)
                .opacity(on.contains(id) ? 1 : 0.6)
                Divider()
            }
        }
    }

    /// What the folder is, as the server says it (`text` of `GET /api/teams/inspect`).
    private var inspectLine: String {
        if path.trimmingCharacters(in: .whitespaces).isEmpty { return L.text("先选一个目录") }
        return inspect?["text"].string ?? L.text("检查中…")
    }

    /// Edits not saved yet, so Cancel and Esc ask before throwing them away.
    private var dirty: Bool { initial.map { $0 != snapshot } ?? false }
    private var snapshot: [String] {
        let cloneSpec = on.sorted().map { id in "\(id):\(clones[id] ?? 1)" }.joined(separator: ",")
        return [name, path, lead, cloneSpec]
    }
    @Local private var initial: [String]?

    private func setup() {
        defer { initial = snapshot }
        let isNew = original["id"].str.isEmpty
        name = original["name"].str
        path = original["path"].str
        let rawMembers = original["members"].array
        let members = rawMembers.map { $0["employee"].str }
        // Saved as the server keeps them: within the limit, the lead with one.
        clones = Dictionary(rawMembers.map { ($0["employee"].str, $0["clones"].int ?? 1) }) { a, _ in a }
        // A new team starts with the members the server proposes (the lead's group).
        lead = original["lead"].truthy ? original["lead"].str : store.newTeam["lead"].str
        on = Set(isNew ? store.newTeam["members"].strings : members)
    }

    /// Take group `g` as the team's members: those bound to an Agent, one of them that can lead as
    /// the lead (the current lead when it is in the group).
    private func useGroup(_ g: String) {
        let group = store.newTeam["groups"][g]
        on = Set(group["members"].strings)
        let leads = group["leads"].strings
        lead = leads.contains(lead) ? lead : leads.first ?? ""
    }

    private func pickFolder() {
        // A new project starts in a folder that does not exist yet.
        if let u = chooseFolder(prompt: L.text("使用这个文件夹"), start: path, create: true) { path = u.path }
    }

    private func save() {
        // The server keeps the lead to its own limit (`LEAD_CLONES`) whatever is sent for it.
        let members = store.employees.map(\.id).filter { on.contains($0) }.map { id -> JSON in
            let n = clones[id] ?? 1
            return n > 1 ? JSON.object(["employee": JSON(id), "clones": JSON(n)]) : JSON.object(["employee": JSON(id)])
        }
        // The team is saved whole: keep its shared context as saved now.
        let sharedContext = store.team(original["id"].str).map { JSON($0.sharedContext) } ?? original["sharedContext"]
        let body: JSON = ["id": original["id"], "name": JSON(name), "path": JSON(path), "lead": JSON(lead), "members": .array(members), "sharedContext": sharedContext]
        $saving.run {
            do {
                let saved = try await store.save(.teams, body)
                store.show(L.text("已保存团队 \(saved["name"].str)"))
                dismiss()
                store.open(.home(saved["id"].str))
            } catch { store.fail(error) }
        }
    }

    private func remove() {
        guard confirm(L.text("删除团队「\(original["name"].str)」？"), L.text("任务记录会保留，在侧栏的「团队」里还能找到。"), ok: L.text("删除")) else { return }
        Task {
            do {
                try await store.delete(.teams, original["id"].str)
                dismiss()
                if let first = store.teams.first { store.open(.home(first.id)) } else { store.open(.newTeam) }
            } catch { store.fail(error) }
        }
    }
}

/// A team's shared context, on its own: what every goal and Loop of the team is given.
/// Opened from the team page, or from a delivered run with the lead's suggested lines added
/// (those count as unsaved). The members stay in the team settings.
// @project-doc docs/domains/20261031-agents_and_employees.md#team_shared_context
struct SharedContextEditor: View {
    let store: AppStore
    let original: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var draft = ""
    @Local private var saving = false

    /// What is saved now; the sheet may have opened with lines added to it.
    private var saved: String { store.team(original["id"].str)?.sharedContext ?? original["sharedContext"].str }
    private var dirty: Bool { draft != saved }

    var body: some View {
        SheetLayout(title: L.text("共享资料 · \(original["name"].str)"),
                    subtitle: L.text("产品定位、目标用户、约定、重要文件位置……每次任务都交给团队，写过的不再重复调研或问你。"), scrolls: false) {
            VStack(alignment: .leading, spacing: 8) {
                TextArea(text: $draft, minHeight: 240, invalid: draft.count > store.sharedContextLimit, label: L.text("共享资料"))
                HStack {
                    if dirty { Text(L.text("还没保存 · 保存后下个任务起生效")).font(.caption).foregroundStyle(Tone.amber.color) }
                    Spacer()
                    Text(verbatim: "\(draft.count) / \(store.sharedContextLimit)").font(.caption.monospacedDigit()).foregroundStyle(draft.count > store.sharedContextLimit ? Tone.red.color : .secondary)
                }
            }
        } footer: {
            SheetActions(primary: L.text("保存"), dirty: dirty, busy: saving, disabled: !dirty || draft.count > store.sharedContextLimit,
                         help: draft.count > store.sharedContextLimit ? L.text("超出 \(store.sharedContextLimit) 字，删掉一些再保存") : "") { save() }
        }
        .frame(minWidth: 560, idealWidth: 600, minHeight: 420, idealHeight: 480)
        .onAppear { draft = original["sharedContext"].str }
    }

    private func save() {
        let body = Team.body(store.team(original["id"].str)?.json ?? original, sharedContext: draft)
        $saving.run {
            do {
                _ = try await store.save(.teams, body)
                store.show(L.text("已保存共享资料"))
                dismiss()
            } catch { store.fail(error) }
        }
    }
}

extension WaitingRow {
    /// What waits on the person in one team, one row per goal or Loop, newest first, as the
    /// server folds the inbox's entries (`byTeam` of `GET /api/inbox`): the same entries as the
    /// inbox, so the team's count in the sidebar, its page and the inbox agree.
    // @project-doc docs/architecture/20261206-macos_screens.md#screens_team_home
    @MainActor package static func rows(in team: Team, store: AppStore, loops: LoopsStore) -> [WaitingRow] {
        (store.inbox.byTeam[team.id]?.array ?? []).map { w in
            let run = w["run"].str
            return WaitingRow(id: run, owner: Owner(w["owner"].str), run: store.attention.first { $0["id"].str == run } ?? .null,
                              loop: w["loop"].string.flatMap { id in loops.loops.first { $0["id"].str == id } },
                              title: w["title"].str, label: w["label"].str, tone: w.tone(.amber),
                              entries: w["entries"].strings.compactMap { k in store.inbox.pending.first { $0.key == k } })
        }
    }
}
