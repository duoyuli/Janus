import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// Over a task or a chat: the project it is in and its title; how it stands, what can be done to
/// the whole of it, who is on it, and the panel's tabs.
package struct SessionBar: View {
    let run: RecordModel
    let st: Served.Record
    /// What the plan's tab is called; nil while there is nothing for a panel to show.
    let plan: String?
    /// The title is being changed here. The lists have their own field for it (`AppStore.renaming`).
    @Local private var renaming = false
    @Local private var overTitle = false

    package init(run: RecordModel, st: Served.Record, plan: String?) {
        self.run = run
        self.st = st
        self.plan = plan
    }

    package var body: some View {
        Bar {
            if let project = run.projectName { Crumb(project) { run.store.open(.project(run.projectId)) } }
            if renaming {
                RenameField(title: st.title, in: .bar, commit: { t in
                    renaming = false
                    Task { await run.store.rename(run.id, owner: run.owner, to: t) }
                }, cancel: { renaming = false })
            } else {
                title
            }
            // Apart from the title's pencil: the title is only what the lists call it, the goal is
            // what the lead works toward.
            if !run.isChat, plan != nil {
                Button { run.store.show(.goal(run)) } label: { Label(L.text("目标"), systemImage: "scope") }
                    .buttonStyle(.option).fixedSize()
                    .help(L.text("看整段目标，或者改了告诉负责人"))
            }
        } trail: {
            // One that waits in the queue says so, and what can be done, on its page.
            if let plan {
                status.padding(.trailing, 4)
                controls
                people
                HStack(spacing: 0) {
                    toggle(.changes, "plusminus", L.text("改动"))
                    toggle(.plan, "checklist", plan)
                    toggle(.files, "doc.text", L.text("产出"))
                }
            }
        } menu: {
            SessionMenu(run: run, st: st, renaming: $renaming)
        }
    }

    /// The title, with a pencil while the pointer is there: a click on either changes the name alone.
    private var title: some View {
        Button { renaming = true } label: {
            HStack(spacing: 6) {
                Text(verbatim: st.title).font(.strong).truncationMode(.tail)
                Image(systemName: "pencil").font(.icon(.small)).foregroundStyle(Color.faint).opacity(overTitle ? 1 : 0).accessibilityHidden(true)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(run.isReplaying)
        .onPointer { overTitle = $0 && !run.isReplaying }
        .help(L.text("\(st.title)\n点一下改名字，目标不变"))
        .accessibilityLabel(st.title).accessibilityHint(L.text("重命名"))
        .accessibilityAddTraits(.isHeader)
    }

    /// What waits on the person, else the clock while it works, else how it stands. A chat that
    /// only waits for the next message says nothing.
    @ViewBuilder private var status: some View {
        let (text, tone) = st.capsule
        if run.isReplaying {
            Text(L.text("回放")).font(.note).foregroundStyle(Color.dim)
        } else if tone.needsPerson, !run.isChat || !st.cards.isEmpty || !st.quota.isEmpty || st.run.status == .failed {
            let words = Text(verbatim: text).font(.note.weight(.medium)).foregroundStyle(Color.you)
            if st.feed.mentions.isEmpty { words } else {
                Button { run.nextMention() } label: { words.contentShape(Rectangle()) }.buttonStyle(.plain)
                    .help(L.text("到对话里等你处理的地方，再点看下一件"))
            }
        } else if run.isChat {
            EmptyView()
        } else if run.elapsedTicks, tone == .blue {
            TimelineView(.periodic(from: .now, by: 1)) { ctx in
                let ms = run.elapsedMs(at: ctx.date.timeIntervalSince1970 * 1000) ?? 0
                Text(verbatim: L.elapsed(ms)).font(.mono).foregroundStyle(Color.dim).help(text)
                    .accessibilityLabel("\(text) · \(L.dur(Double(ms)))")
            }
        } else {
            // A stopped goal nothing can be done in says so itself.
            Text(verbatim: st.page.subtitle ?? text).font(.note).foregroundStyle(Color.dim)
        }
    }

    /// Pause and stop, as the server allows them; a temporary chat goes into a project.
    @ViewBuilder private var controls: some View {
        if !run.isChat {
            let paused = st.run.paused
            HStack(spacing: 6) {
                if st.allowed.ok(paused ? "resume" : "pause") {
                    Button(paused ? L.text("继续") : L.text("暂停")) { Task { await run.togglePause() } }
                        .help(paused ? L.text("接着派活（⇧⌘P）") : L.text("不再派新活，已开工的照常做完（⇧⌘P）"))
                }
                if st.allowed.ok("cancel") {
                    Button(L.text("停止")) { cancelRun(run) }.help(L.text("结束这个任务的所有会话"))
                }
            }
            .buttonStyle(.line).controlSize(.small)
        } else if run.projectId.isEmpty, !run.isReplaying {
            Button { run.movingOpen.toggle() } label: { Label(L.text("放进项目"), systemImage: "folder") }
                .buttonStyle(.option)
                .disabled(!st.allowed.ok("project")).help(st.allowed.why("project"))
                .picker(isPresented: Binding(get: { run.movingOpen }, set: { run.movingOpen = $0 }), width: 290) { ProjectChoices(run: run) }
        }
    }

    /// Who is on it, and the way to bring in more.
    @ViewBuilder private var people: some View {
        let who = run.present
        let faces = Faces(who.map(\.person), size: 18, most: 4)
        if run.projectId.isEmpty || run.isReplaying || !st.allowed.ok("crew") {
            faces.padding(.horizontal, 8).help(who.map(\.name).joined(separator: L.text("、")) + (st.allowed.why("crew").isEmpty ? "" : "\n" + st.allowed.why("crew")))
        } else {
            Button { run.crewOpen.toggle() } label: {
                HStack(spacing: 6) {
                    faces
                    if run.isChat { Text(L.text("拉人")) }
                    Image(systemName: "plus").font(.icon(.small, .medium))
                }
            }
            .buttonStyle(.option)
            .help(run.isChat ? L.text("拉人一起做") : L.text("加人或换人"))
            .accessibilityLabel(run.isChat ? L.text("拉人一起做") : L.text("加人或换人"))
            .popover(isPresented: Binding(get: { run.crewOpen }, set: { run.crewOpen = $0 }), width: Popover.table) { CrewPopover(run: run) }
        }
    }

    private func toggle(_ panel: RunPanel, _ symbol: String, _ label: String) -> some View {
        let on = run.panel == panel
        return IconButton(symbol: symbol, label: label, color: on ? .ink : .dim) { run.toggle(panel) }
            .background(on ? Color.picked : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
            .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// What can be done to the open task or chat: the bar's 「…」, and a right click on the bar.
package struct SessionMenu: View {
    let run: RecordModel
    let st: Served.Record
    /// The title's own field in the bar.
    @Binding var renaming: Bool
    @AppStorage(SessionDensity.key, store: .janus) private var density = SessionDensity.summary
    @Environment(\.reveal) private var reveal

    package init(run: RecordModel, st: Served.Record, renaming: Binding<Bool>) {
        self.run = run
        self.st = st
        _renaming = renaming
    }

    package var body: some View {
        let store = run.store
        Button(L.text("重命名")) { renaming = true }.disabled(run.isReplaying)
        if let git = st.page.git, git.targets.count > 1, !run.isReplaying {
            Menu(L.text("结果合并到哪里")) { MergeTargets(run: run, git: git) }
        }
        if store.project(run.projectId) != nil {
            Button(L.text("在这个项目里新建")) { store.open(.start(.project(run.projectId))) }
            ProjectHubItem(store: store, project: run.projectId)
        }
        let dir = st.run.workdir
        Button(L.text("在 Finder 中显示")) { reveal(URL(fileURLWithPath: dir)) }
            .disabled(dir.isEmpty || !FileManager.default.fileExists(atPath: dir))
        Divider()
        // Not a Toggle: the app's own switch style does not draw in a menu.
        Button { density = density == .detail ? .summary : .detail } label: {
            if density == .detail { Label(L.text("显示全部过程"), systemImage: "checkmark") } else { Text(L.text("显示全部过程")) }
        }
        if st.page.summary != nil { Button(L.text("复制交付摘要")) { run.copySummary() } }
        if !run.isChat { Button(L.text("查看审计日志")) { run.showAudit() } }
        Button(L.text("导出审计日志…")) { run.exportLog() }
        Divider()
        Button(L.text("删除…"), role: .destructive) { Task { await run.delete() } }
            .disabled(!run.state.allowed.ok("delete"))
    }
}

/// The projects a temporary chat can go into, with what it said and the files it wrote.
struct ProjectChoices: View {
    let run: RecordModel

    var body: some View {
        PickSection(L.text("放进哪个项目"))
        Text(L.text("聊过的内容和写好的文件一起带过去，之后就在项目的文件夹里干活。")).font(.note).foregroundStyle(Color.dim)
            .fixedSize(horizontal: false, vertical: true).padding(.horizontal, 9).padding(.bottom, 6)
        ForEach(run.store.projects) { p in
            PickRow(title: p.name, detail: L.tilde(p.path)) {
                run.movingOpen = false
                Task { await run.act(.project(p.id)) }
            }
        }
        if run.store.projects.isEmpty { EmptyNote(L.text("还没有项目，先在侧栏新建一个。")).padding(9) }
    }
}

/// Bringing others into a chat, or changing who is on a task: the team as it is, to add to and take
/// from, or one of the presets. What was said stays; a chat becomes a task with its id kept.
struct CrewPopover: View {
    let run: RecordModel
    @Local private var crew: Crew
    @Local private var adding = false
    @Local private var sending = false
    @Local private var probe = UUID()
    /// Who is on it now.
    private let now: Crew

    init(run: RecordModel) {
        self.run = run
        now = run.crewNow ?? Crew(lead: nil, seats: [])
        _crew = Local(initialValue: run.store.settled(now))
    }

    /// The lead of a task under way stays (the server refuses another).
    private var leadStays: Bool { !run.isChat && !run.members.isEmpty }

    var body: some View {
        let store = run.store
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(run.isChat ? L.text("拉人进来，接着做") : L.text("加人或换人")).font(.section)
                Text(line).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            }
            let edited = Binding(get: { crew }, set: { c in if !leadStays || c.lead == crew.lead { crew = c } })
            CrewRows(store: store, crew: edited, leadStays: leadStays)
            AddPeople(store: store, title: L.text("加人"), crew: edited, open: $adding, leadStays: leadStays)
            if !store.presets.isEmpty, !leadStays {
                FlowLayout(spacing: 8) {
                    Text(L.text("或直接用")).font(.note).foregroundStyle(Color.faint)
                    ForEach(store.presets) { p in Button(p.name) { use(p) }.controlSize(.small).help(p.line) }
                }
            }
            HStack(spacing: 8) {
                Spacer()
                Button(L.text("取消")) { run.crewOpen = false }.buttonStyle(.line).keyboardShortcut(.cancelAction)
                let label = run.isChat ? L.text("开始一起做") : L.text("就这样改")
                let off = sending || crew.sessions < 2 || (!leadStays && store.leadProblem(crew) != nil) || crew.same(now)
                Button(label, action: send).buttonStyle(.primary).disabled(off)
                    .probedButton(label, id: probe, enabled: !off, action: send)
            }
        }
    }

    private func send() {
        $sending.run { if await run.act(.crew(crew)) { run.crewOpen = false } }
    }

    private var line: String {
        guard run.isChat, let one = now.seats.first?.who else { return L.text("前面的内容都保留。负责人会知道谁来了、谁走了；走的人做完的事都在。") }
        let name = run.store.person(one).name
        return run.store.canLead(one) ? L.text("前面的对话都保留。\(name) 已经了解情况，默认由它当负责人。") : L.text("前面的对话都保留。\(name) 不能当负责人，要选一位能当的。")
    }

    /// The preset's team, with the one already in the chat kept, who leads it when they can.
    private func use(_ preset: Preset) {
        var team = preset.crew
        if run.isChat, let one = now.seats.first, !team.has(one.who) {
            team.seats.insert(one, at: 0)
            if run.store.canLead(one.who) { team.lead = one.who }
        } else {
            team.preset = preset.id
        }
        crew = run.store.settled(team)
    }
}
