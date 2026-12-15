import AppKit
import SwiftUI

/// The window: teams, their runs and the settings in the sidebar; the chosen screen on the right.
struct MainView: View {
    let store: AppStore
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            split
            // Settings float over the window in a centered panel instead of opening another one;
            // closing them shows the screen that was there, unchanged.
            if store.showingSettings {
                SettingsView(store: store)
                    .transition(reduceMotion ? .opacity : .opacity.combined(with: .scale(scale: 0.98)))
            }
        }
        .animation(Motion.quick(reduceMotion), value: store.showingSettings)
        // What the app tells the person comes in at the top right, above the settings too, the
        // way the system's notifications do; never from below, over what they are working on. Only
        // the notice is animated, not the window under it.
        // What went wrong stays under it until it is closed (`ProblemStack`).
        .overlay(alignment: .topTrailing) {
            VStack(alignment: .trailing, spacing: 8) {
                if let t = store.toast {
                    Toast(text: t) { store.toast = nil }
                        .transition(reduceMotion ? .opacity : .move(edge: .trailing).combined(with: .opacity))
                }
                ProblemStack(store: store)
                    .transition(reduceMotion ? .opacity : .move(edge: .trailing).combined(with: .opacity))
            }
            .padding(.top, 12).padding(.trailing, 16)
            .animation(Motion.quick(reduceMotion), value: store.toast)
            .animation(Motion.quick(reduceMotion), value: store.problems)
        }
        // A chat's proposal of digital employees, created once the person has looked.
        .sheet(isPresented: Binding(get: { store.proposalSheet != nil }, set: { if !$0 { store.closeProposal() } })) {
            ProposalSheetView(store: store)
        }
        .tint(Color.accent)
        .disclosureGroupStyle(.row)
    }

    private var split: some View {
        NavigationSplitView {
            Sidebar(store: store)
                .tourSpot(.sidebar, store.tourStage)
                .tourLayer(store, card: false)
                .navigationSplitViewColumnWidth(min: 220, ideal: 260, max: 340)
        } detail: {
            // The toolbar goes on a container that stays the same view whatever page is shown: on
            // the page itself, a conversation following a streaming reply jumped back a few
            // points at a time (the chats end-to-end scenario checks it).
            ZStack {
                detail
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Color.page)
            }
            .tourLayer(store, card: true)
            // One way back and forth on every page, as in Finder: ⌘[ and ⌘] do the same.
            .toolbar {
                ToolbarItemGroup(placement: .navigation) {
                    Button { store.back() } label: { Label(L.text("返回"), systemImage: "chevron.backward") }
                        .disabled(!store.canGoBack)
                        .help(L.text("返回（⌘[）"))
                    Button { store.goForward() } label: { Label(L.text("前进"), systemImage: "chevron.forward") }
                        .disabled(store.forwardStack.isEmpty)
                        .help(L.text("前进（⌘]）"))
                }
            }
        }
        .sheet(isPresented: Binding(get: { store.editingTeam != nil }, set: { if !$0 { store.editingTeam = nil } })) {
            if let team = store.editingTeam { TeamEditor(store: store, original: team) }
        }
        .sheet(isPresented: Binding(get: { store.guide.shown }, set: { if !$0 { store.guide.close() } })) {
            GuideSheet(store: store)
        }
        .sheet(isPresented: Binding(get: { store.editingSharedContext != nil }, set: { if !$0 { store.editingSharedContext = nil } })) {
            if let team = store.editingSharedContext { SharedContextEditor(store: store, original: team) }
        }
        .sheet(isPresented: Binding(get: { store.editingLoop != nil }, set: { if !$0 { store.editingLoop = nil } })) {
            if let l = store.editingLoop { LoopEditor(store: store, original: l) }
        }
        .sheet(isPresented: Binding(get: { store.editingMemory != nil }, set: { if !$0 { store.editingMemory = nil } })) {
            if let m = store.editingMemory { MemoryEditor(store: store, original: m) }
        }
    }

    @ViewBuilder private var detail: some View {
        switch store.screen {
        case .inbox:
            InboxView(store: store)
        case .newChat:
            NewChatView(store: store)
        case .steward:
            StewardView(store: store)
        case .home(let id):
            if let team = store.team(id) { HomeView(store: store, team: team).id(id) }
            else if let past = store.pastTeams.first(where: { $0["id"].str == id }) { PastTeamView(store: store, team: past) }
            else { NoTeamView(store: store) }
        case .run, .solo:
            if let run = store.run { RunView(run: run) }
        case .newTeam:
            NoTeamView(store: store)
        case nil:
            ProgressView()
        }
    }
}

/// The sidebar in three parts: the inbox at the top (across everything, always in sight), then the
/// teams (one row each: its members, Loops and run records are on its page) and the chats with
/// one digital employee, which follow one another in one scrolling list. Chats lead with the
/// employee they are with.
// @project-doc docs/architecture/20261206-macos_screens.md#screens
struct Sidebar: View {
    let store: AppStore

    var body: some View {
        let current = store.currentTeam
        // The inbox stays in sight; the two histories follow one another and scroll together, so a
        // short run list leaves no gap above the chats. Laid out by hand rather than in a List, so
        // headings, cards and records line up with the inbox.
        // Calm, like a source list: grey section labels instead of icons and rules, one line per
        // item, the open one on a white card.
        VStack(alignment: .leading, spacing: 0) {
            InboxButton(store: store).padding(.top, 10)
            ScrollView {
                VStack(alignment: .leading, spacing: 1) {
                    // The person's own steward: a section of its own, apart from teams and chats.
                    SidebarHeading(title: L.text("管家"))
                    StewardButton(store: store)
                    // Every team, one row each: a click opens it (its run records are on its
                    // page), the plus makes a new one.
                    SidebarHeading(title: L.text("团队"), plus: L.text("新建团队…")) {
                        store.editingTeam = AppStore.blankTeam
                    }
                    ForEach(store.teams, id: \.self) { team in
                        TeamRow(store: store, team: team, current: team.id == current?.id)
                    }
                    // Deleted teams whose runs stay, so those runs are still found.
                    ForEach(store.pastTeams, id: \.self) { team in
                        let open: Bool = { if case .home(let id) = store.screen { return id == team["id"].str } else { return false } }()
                        SidebarItem(title: L.text("\(team["name"].str)（已删除）"), selected: open, help: L.text("已删除的团队，留下 \(team["runs"].int ?? 0) 个任务记录"),
                                    action: { store.open(.home(team["id"].str)) }) {
                            InitialMark(text: team["name"].str, selected: open).opacity(0.6)
                        }
                        .foregroundStyle(.secondary)
                    }
                    SidebarHeading(title: L.text("对话"), plus: L.text("新对话：和一个 Agent 或数字员工一对一聊（⌥⌘N）")) { store.open(.newChat) }
                    chatRows()
                }
                .padding(.bottom, 10)
                // A team or chat that comes or goes slides in or out; the rest stays put.
                .animation(Motion.quick, value: store.teams.map(\.id) + store.chats.map { $0["id"].str })
            }
        }
        .background(Color.sidebar.ignoresSafeArea())
        .safeAreaInset(edge: .bottom) {
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Dot(tone: .green)
                    Text(L.text("服务已连接"))
                        .font(.caption).foregroundStyle(.secondary)
                        .help(L.text("Janus 服务地址：\(store.api.base.host ?? ""):\(String(store.api.base.port ?? 80))"))
                    Spacer()
                    Button { store.openSettings(store.settingsTab) } label: { Label(L.text("设置"), systemImage: "gearshape") }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                        .help(L.text("设置（⌘,）"))
                }
                UpdateBadge(updater: Updater.shared) { store.openSettings(.updates) }
                if !store.sourceUpdates.isEmpty {
                    Button { store.openLibrary(.skill) } label: {
                        Label(L.text("\(store.sourceUpdates.count) 个资源来源有更新"), systemImage: "arrow.down.circle")
                            .font(.caption).foregroundStyle(Tone.blue.color)
                    }
                    .buttonStyle(.plain)
                    .help(store.sourceUpdates.map { $0["repo"].str }.joined(separator: L.text("、")) + L.text("：GitHub 上有新的提交，打开资源库更新"))
                }
                if let n = store.serverNotice { Text(n).font(.caption2).foregroundStyle(Tone.amber.color).fixedSize(horizontal: false, vertical: true) }
            }
            .padding(.horizontal, 14).padding(.vertical, 8)
            .background(Color.sidebar)
        }
    }

    private func shown(_ id: String) -> Bool { store.shownRun == id }

    /// The chats: who each one is with, its first message, the steward's name on one it started,
    /// and a count when something waits on the person; not whether its session is open, which comes
    /// and goes (issue #12). Every one of them: scrolling to the last reads the next page.
    @ViewBuilder private func chatRows() -> some View {
        ForEach(store.chats, id: \.self) { c in
            let member = c["snapshot"]["members"][0]
            let waiting = store.inbox.waiting(run: c["id"].str)
            let (label, _) = runLabel(c)
            let project = c["project"].string
            let place = project.map { " · \($0)" } ?? ""
            let steward = RunOrigin(c["origin"].str) == .steward
            let by = steward ? " · " + L.text("\(store.stewardName) 开的") : ""
            let trailing = [project, steward ? store.stewardName : nil].compactMap { $0 }.joined(separator: " · ")
            SidebarItem(title: c["title"].str, selected: shown(c["id"].str), waiting: waiting, trailing: trailing.isEmpty ? nil : trailing,
                        help: "\(member["name"].str)\(place)\(by) · \(label) · \(L.dateTime(c["createdAt"].double ?? 0))",
                        accessibility: L.text("和 \(member["name"].str) 的对话\(place)，\(label)"),
                        action: { store.open(.solo(c["id"].str)) }) {
                if c["snapshot"]["chat"]["with"].str == "agent" {
                    AgentMark(selected: shown(c["id"].str))
                } else {
                    InitialMark(text: member["name"].str, selected: shown(c["id"].str))
                }
            }
            .contextMenu {
                if c["snapshot"]["chat"]["dir"].str == "project" {
                    Button(L.text("在这个项目里开新对话")) { store.chatIn(c["workdir"].str) }
                    Divider()
                }
                Button(L.text("删除对话…"), role: .destructive) { Task { await store.deleteRun(c["id"].str) } }
            }
            .onAppear { if c == store.chats.last { Task { await store.chatList.loadMore() } } }
        }
        if let problem = store.chatList.problem {
            ProblemNote(problem: problem, store: store) { await store.chatList.retry() }.padding(.vertical, 6)
        } else if store.chatList.more {
            ProgressView().controlSize(.small).frame(maxWidth: .infinity).padding(.vertical, 6)
        }
    }
}

/// A section label of the sidebar: small grey text, and a quiet plus where something can be
/// started there. Sections are told apart by these labels and the space above them, not by rules.
struct SidebarHeading: View {
    let title: String
    var plus: String?
    var action: () -> Void = {}

    var body: some View {
        HStack(spacing: 6) {
            Text(title)
            Spacer(minLength: 6)
            if let plus {
                IconButton(symbol: "plus", label: plus, size: 11, action: action)
            }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .padding(.horizontal, 20)
        .padding(.top, 18)
        .padding(.bottom, 4)
        .accessibilityAddTraits(.isHeader)
    }
}

/// One item of the sidebar, on one line: what leads it, its name, a count when something waits on
/// the person, a small green dot while it is at work. The open one sits on a white card with a
/// faint shadow. Details go in the tooltip.
struct SidebarItem<Lead: View>: View {
    let title: String
    let selected: Bool
    var waiting = 0
    var live = false
    /// Grey words at the end, before the count: the project a chat works in, and the steward on one it started.
    var trailing: String?
    var help = ""
    var accessibility = ""
    let action: () -> Void
    @ViewBuilder var lead: Lead

    var body: some View {
        Button(action: action) {
            HStack(spacing: 9) {
                lead.frame(width: 18)
                Text(title).lineLimit(1)
                Spacer(minLength: 4)
                if let trailing {
                    Text(verbatim: trailing).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        .frame(maxWidth: 80, alignment: .trailing)
                }
                if waiting > 0 {
                    WaitingCount(n: waiting)
                } else if live {
                    Dot(tone: .green)
                }
            }
            .foregroundStyle(Color.primary)
            .padding(.horizontal, 10).padding(.vertical, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background {
                if selected {
                    RoundedRectangle(cornerRadius: Radius.control).fill(Color.card)
                        .shadow(color: .black.opacity(0.08), radius: 1.5, y: 1)
                }
            }
            .contentShape(RoundedRectangle(cornerRadius: Radius.control))
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        .help(help)
        .accessibilityValue(accessibility)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .padding(.horizontal, 10)
    }
}

/// A name's first character in a thin rounded outline: the line-icon look for items that have no
/// icon of their own (teams, the employee of a chat).
struct InitialMark: View {
    let text: String
    let selected: Bool

    var body: some View {
        Text(String(text.prefix(1)).uppercased())
            .font(.system(size: 10, weight: .semibold))
            .frame(width: 17, height: 17)
            .foregroundStyle(selected ? Color.primary : Color.secondary)
            .overlay(RoundedRectangle(cornerRadius: Radius.chip).strokeBorder(selected ? Color.primary.opacity(0.7) : Color.secondary.opacity(0.6), lineWidth: 1.1))
            .accessibilityHidden(true)
    }
}

/// A first step's number in a small circle, or a tick once it is done.
struct StepMark: View {
    let n: Int
    let done: Bool

    var body: some View {
        Text(done ? "✓" : "\(n)")
            .font(.caption.weight(.bold))
            .frame(width: 18, height: 18)
            .background((done ? Tone.green.color : Color.secondary).opacity(0.18), in: Circle())
            .accessibilityLabel(done ? L.text("已完成") : L.text("第 \(n) 步"))
    }
}

/// 「开始使用 Janus」 (Get Started): steps still missing before a first run can start.
struct GetStartedBar: View {
    let store: AppStore
    var body: some View {
        let steps = store.getStarted
        if !steps.allSatisfy(\.done) {
            Card(tint: .accent) {
                HStack(spacing: 14) {
                    Text(L.text("开始使用 Janus")).font(.headline)
                    ForEach(Array(steps.enumerated()), id: \.offset) { i, s in
                        StepMark(n: i + 1, done: s.done)
                        Text(s.text).foregroundStyle(s.done ? .secondary : .primary).padding(.leading, -9)
                    }
                    Spacer()
                    AgentSetupButton(store: store, place: .home)
                    if let next = steps.first(where: { !$0.done }) {
                        Button(next.text) { store.take(next.step) }
                            .buttonStyle(.primary)
                    }
                }
            }
        }
    }
}

struct NoTeamView: View {
    let store: AppStore
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                GetStartedBar(store: store)
                EmptyState(title: L.text("还没有团队"), detail: L.text("团队 = 一个目录 + 一组数字员工")) {
                    HStack {
                        Button(L.text("新建团队")) { store.editingTeam = AppStore.blankTeam }
                            .buttonStyle(.primary)
                        Button(L.text("先看一次演示")) { store.startTour() }
                    }
                }
            }
            .padding(24)
            .frame(maxWidth: 860)
        }
        .navigationTitle(L.text("新建团队"))
    }
}

/// A new Janus in the sidebar: one click opens the updates pane, the progress while it installs,
/// or why it failed.
struct UpdateBadge: View {
    let updater: Updater
    var open: () -> Void = {}

    var body: some View {
        switch updater.state {
        case .available:
            Button { open() } label: {
                Label(L.text("Janus \(Updater.label(updater.latest?.version ?? "")) 可以更新"), systemImage: "arrow.down.app.fill")
                    .font(.caption.weight(.semibold)).foregroundStyle(Color.accentColor)
            }
            .buttonStyle(.plain)
            .help(L.text("去「设置 › 关于 › 更新」看更新内容并安装"))
        case .ready:
            Button { open() } label: {
                Label(L.text("Janus \(Updater.label(updater.latest?.version ?? "")) 已下载，空闲时更新"), systemImage: "arrow.down.app")
                    .font(.caption).foregroundStyle(.secondary)
            }
            .buttonStyle(.plain)
            .help(L.text("没有任务和对话在跑时自动重开换上；去「设置 › 关于 › 更新」可以现在更新"))
        case .downloading, .verifying, .relaunching:
            HStack(spacing: 6) { ProgressView().controlSize(.mini); Text(updater.state.workingText ?? "").font(.caption).foregroundStyle(.secondary) }
        case .failed(let problem) where updater.latest != nil:
            VStack(alignment: .leading, spacing: 2) {
                Text(problem.title).font(.caption2).foregroundStyle(Tone.red.color).fixedSize(horizontal: false, vertical: true)
                // With automatic updates on, a retry waits like any automatic update; otherwise it asks
                // first when runs are at work.
                Button(L.text("重试更新")) {
                    Task {
                        if updater.automatic { await updater.install(now: false) } else if await updater.mayInterrupt() { await updater.install() }
                    }
                }.buttonStyle(.link).font(.caption)
            }
        default:
            EmptyView()
        }
    }
}

/// The global inbox: everything across teams that waits on the person. It sits above the
/// team card because it is personal and spans every team, not part of the one open.
struct InboxButton: View {
    let store: AppStore

    private var on: Bool {
        if case .inbox = store.screen { return true }
        return false
    }

    var body: some View {
        let n = store.inbox.pending.count
        SidebarItem(title: L.text("收件箱"), selected: on, waiting: n, help: L.text("所有团队的待处理"),
                    accessibility: n > 0 ? L.text("所有团队，\(n) 件待处理") : L.text("所有团队"),
                    action: { store.open(.inbox) }) {
            Image(systemName: "tray").foregroundStyle(on ? Color.primary : Color.secondary)
        }
    }
}

/// The steward, by its name, in a section of its own above the teams. Its
/// proposals waiting for approval are counted; the dot shows while it is at work.
struct StewardButton: View {
    let store: AppStore

    private var on: Bool {
        if case .steward = store.screen { return true }
        return false
    }

    var body: some View {
        SidebarItem(title: store.stewardName, selected: on, live: store.steward?["working"].string != nil,
                    help: L.text("你的管家：简报、跟进和个人 Wiki"),
                    action: { store.open(.steward) }) {
            Image(systemName: "person.crop.circle").foregroundStyle(on ? Color.primary : Color.secondary)
        }
        .task { if !store.stewardRead.asked { await store.loadSteward() } }
    }
}

/// One team in the sidebar, on one line led by its initial: a click opens its page (its run
/// records are there), and a right click sets it up. The current one is highlighted on its page and while
/// one of its runs is open; how many things its runs wait on the person for is counted.
// @project-doc docs/architecture/20261206-macos_screens.md#screens
struct TeamRow: View {
    let store: AppStore
    let team: Team
    let current: Bool

    private var shown: Bool {
        guard current else { return false }
        switch store.screen {
        case .home(let id): return id == team.id
        case .run(let id): return store.runs(of: team).contains { $0["id"].str == id }
        case .solo(let id): return store.loops(of: team.id).contains { $0["solo"].str == id }
        default: return false
        }
    }

    // The sidebar lists teams only: a team's Loops are on its page, and count here.
    var body: some View {
        let waiting = store.inbox.waiting(team: team.id)
        let working = store.workingTeams.contains(team.id)
        SidebarItem(title: team.name, selected: shown, waiting: waiting, live: working, help: L.tilde(team.path),
                    accessibility: waiting == 0 ? "" : L.text("\(waiting) 件待处理"),
                    action: { store.open(.home(team.id)) }) {
            InitialMark(text: team.name, selected: shown)
        }
        .contextMenu {
            Button(L.text("在这里对话")) { store.chatIn(team.path) }
            Button(L.text("团队设置…")) { store.editingTeam = team.json }
            Button(L.text("在 Finder 中显示")) { NSWorkspace.shared.open(URL(fileURLWithPath: team.path)) }
        }
    }
}
