import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// Team Loops in the app: the section on a team's home, the form to make or change one,
/// and its page (its session and what it dispatched).

/// What the app says about a Loop: its schedule, what it is doing now and when it wakes, as the
/// server words it (`GET /api/loops`, `backend/crates/janus-solos/src/loops/words.rs`). Its times are
/// written there in Janus's time zone; the app converts none of them through this Mac's.
package enum LoopText {
    package static func schedule(_ l: JSON) -> String { l["scheduleText"].str }

    /// The time it asked for itself (`next_wake`) and why, when that is what wakes it next.
    package static func asked(_ l: JSON) -> String? { l["asked"]["text"].string }

    /// How many runs it dispatched.
    package static func dispatchedCount(_ l: JSON) -> Int { l["dispatchedCount"].int ?? 0 }

    /// The phase as a pill: idle (with when it wakes, unless `short`), working, paused, error.
    package static func phase(_ l: JSON, short: Bool = false) -> (String, Tone) {
        let (text, tone) = servedPill(l["pill"])
        return (short ? text : l["phaseLine"].str, tone)
    }
}

/// The Loops of one team, the right-hand column of its page (under what waits on the person
/// when the window is narrow). One compact row each, the ones to look at first on top; a few at a
/// time, the rest a click away.
// @project-doc docs/architecture/20261206-macos_screens.md#loops
package struct LoopSection: View {
    let store: AppStore
    let loops: LoopsStore
    let team: Team
    @Local private var all = false

    package init(store: AppStore, loops: LoopsStore, team: Team) {
        self.store = store
        self.loops = loops
        self.team = team
    }

    static let shown = 4

    package var body: some View {
        let list = loops.loops(of: team.id)
        VStack(alignment: .leading, spacing: 6) {
            SectionTitle(title: L.text("值班")) {
                IconButton(symbol: "plus", label: L.text("新建值班")) { loops.editingLoop = LoopsStore.blankLoop(team.id) }
            }
            // What a Loop is, until there is one to show it.
            if list.isEmpty {
                Text(L.text("按时间表开工：看一眼、做判断，要改的事派成任务")).font(.callout).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Card(padding: 4) {
                    let rows = all ? list : Array(list.prefix(Self.shown))
                    ForEach(rows, id: \.self) { l in
                        row(l)
                        if l != rows.last { Divider() }
                    }
                    if list.count > Self.shown {
                        Divider()
                        Button(all ? L.text("收起") : L.text("展开全部（\(list.count)）")) { all.toggle() }
                            .buttonStyle(.link).font(.caption)
                            .padding(.horizontal, 10).padding(.vertical, 6)
                    }
                }
            }
        }
    }

    /// Name and state, then the schedule (with when it wakes next) and the first line of what it
    /// said last; one line each. The column is narrow, so the pill keeps to the state alone.
    private func row(_ l: JSON) -> some View {
        let (label, tone) = LoopText.phase(l, short: true)
        let wakes = l["wakes"].string
        let schedule = [LoopText.schedule(l), wakes].compactMap { $0 }.joined(separator: " · ")
        let last = l["status"]["lastSummary"].str
        return Button { store.open(.solo(l["solo"].str)) } label: {
            HStack(alignment: .top, spacing: 8) {
                LoopBadge(size: 20)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(l["title"].str).lineLimit(1)
                        Spacer(minLength: 4)
                        Pill(label, tone)
                    }
                    Text(verbatim: schedule).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    if !last.isEmpty {
                        Text(L.text("上次：\(last)")).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
            }
            .padding(.horizontal, 10).padding(.vertical, 8)
            .contentShape(Rectangle())
            .hoverable(Radius.control)
        }
        .buttonStyle(.plain)
        .help([l["title"].str, schedule, label, last.isEmpty ? "" : L.text("上次：\(last)")].filter { !$0.isEmpty }.joined(separator: "\n"))
    }
}

/// Make a Loop, or change one: what it does each time it wakes, and when it wakes: on a schedule
/// (a common shape or a cron expression, with the next times the server reads from it) or only when
/// called. Its name is optional: the first line of its prompt stands in for it.
package struct LoopEditor: View {
    let store: AppStore
    let loops: LoopsStore
    let original: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var name = ""
    @Local private var prompt = ""
    @Local private var scheduled = true
    /// Which shape of schedule: minutes, hours, daily, weekdays, weekly, monthly or cron.
    @Local private var shape = LoopSchedule.Kind.daily
    @Local private var minutes = 30
    @Local private var hours = 1
    @Local private var hour = 9
    @Local private var minute = 0
    @Local private var weekday = 1
    @Local private var monthDay = 1
    @Local private var cronText = ""
    /// 「接下来：…」, as the server writes when the schedule comes round; empty while unknown.
    @Local private var upcoming = ""
    @Local private var problem: String?
    @Local private var saving = false

    /// Ready-made prompts: a name for the button and the whole prompt it fills in.
    static let examples: [(String, String)] = [
        (L.text("分拣 GitHub issue"), L.text("用 gh 看 <owner/repo> 新开和有更新的 issue。能复现的 bug 和范围清楚的需求派成任务，key 用 github:<owner/repo>#<编号>；只是提问的，直接在 issue 下回答；需求不清楚的问我。")),
        (L.text("每天看 CI"), L.text("看 <owner/repo> 主分支最近的 CI。有失败就找出原因：能修的派成任务，key 用 ci:<运行编号>；偶发的先记下来，连续出现再派。")),
        (L.text("盯依赖更新"), L.text("看项目的依赖有没有新版本。补丁版本直接派成升级任务；大版本先读更新说明，有破坏性改动的问我。key 用 dep:<包名>@<版本>。")),
    ]

    package var body: some View {
        let isNew = original["id"].str.isEmpty
        let team = store.team(original["team"].str)
        let lead = team.flatMap { store.employee($0.lead) }
        // Where it runs and how a Loop works, under the title: read before writing what it should do.
        let place = team.map { team in
            let who = lead?.name ?? ""
            return who.isEmpty ? L.text("在「\(team.name)」值班") : L.text("在「\(team.name)」值班，由负责人「\(who)」来跑")
        }
        SheetLayout(title: isNew ? L.text("新建值班") : L.text("编辑值班"),
                    subtitle: [place, L.text("它自己不改文件，要改的事派成任务，结果到收件箱。")].compactMap { $0 }.joined(separator: "\n")) {
          VStack(alignment: .leading, spacing: 18) {
            FormField(L.text("名字")) {
                TextField(L.text("不填就用提示的第一行"), text: $name)
                    .textFieldStyle(.roundedBorder)
            }

            FormField(L.text("要它做什么")) {
                TextArea(text: $prompt, placeholder: L.text("每次开工都把这段话交给它。写清楚看哪里、什么情况派成任务、什么情况问你。"),
                         minHeight: 150, label: L.text("要它做什么"))
                HStack(spacing: 6) {
                    Text(L.text("从示例开始：")).font(.caption).foregroundStyle(.secondary)
                    ForEach(Self.examples, id: \.0) { name, text in
                        Button(name) { prompt = text }
                            .buttonStyle(.bordered).controlSize(.small)
                            .help(text)
                    }
                }
            }

            FormField(L.text("什么时候开工")) {
                // Two choices as radio buttons; what the schedule says sits under its own choice.
                radio(L.text("按时间表"), selected: scheduled) { scheduled = true }
                if scheduled {
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 8) {
                            Picker(L.text("频率"), selection: $shape) {
                                Text(L.text("每隔几分钟")).tag(LoopSchedule.Kind.minutes)
                                Text(L.text("每隔几小时")).tag(LoopSchedule.Kind.hours)
                                Text(L.text("每天")).tag(LoopSchedule.Kind.daily)
                                Text(L.text("工作日")).tag(LoopSchedule.Kind.weekdays)
                                Text(L.text("每周")).tag(LoopSchedule.Kind.weekly)
                                Text(L.text("每月")).tag(LoopSchedule.Kind.monthly)
                                Divider()
                                Text(L.text("写 cron 表达式")).tag(LoopSchedule.Kind.cron)
                            }
                            .labelsHidden().fixedSize()
                            // Writing the expression starts from the one the form said.
                            .onChange(of: shape) { old, new in
                                if new == .cron, cronText.isEmpty { cronText = schedule(old).cron }
                            }
                            shapeControls
                        }
                        Group {
                            if let problem {
                                Text(problem).foregroundStyle(Tone.red.color)
                            } else if !upcoming.isEmpty {
                                Text(verbatim: upcoming)
                            }
                        }
                        .font(.caption).fixedSize(horizontal: false, vertical: true)
                        Text(scheduleNote).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.leading, 24)
                }
                radio(L.text("只在你叫它时"), selected: !scheduled) { scheduled = false }
                if !scheduled {
                    Text(scheduleNote).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        .padding(.leading, 24)
                }
            }
            .task(id: scheduled ? schedule.cron : "", debounce: .milliseconds(300)) { await check() }
          }
        } footer: {
            // A new Loop can also be made without starting it; the main action starts it at once.
            SheetActions(primary: isNew ? L.text("创建并马上开工") : L.text("保存"), dirty: dirty, busy: saving, disabled: !valid,
                         help: valid ? "" : invalidReason,
                         secondary: isNew ? (L.text("只创建"), { save(wakeNow: false) }) : nil) { save(wakeNow: isNew) }
        }
        .frame(minWidth: 560, idealWidth: 620, minHeight: 480, idealHeight: 640)
        .onAppear { load(); initial = snapshot }
    }

    /// One of the two choices of when it wakes, as a radio button.
    private func radio(_ title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: selected ? "largecircle.fill.circle" : "circle")
                    .foregroundStyle(selected ? Color.accentColor : .secondary)
                    .accessibilityHidden(true)
                Text(title)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? [.isSelected] : [])
    }

    /// The controls of the chosen shape: how many minutes or hours, which day, what time, or the
    /// expression itself.
    @ViewBuilder private var shapeControls: some View {
        let timePicker = ClockPicker(hour: $hour, minute: $minute)
        switch shape {
        case .minutes:
            Picker(L.text("分钟"), selection: $minutes) {
                ForEach(LoopSchedule.minuteChoices, id: \.self) { m in Text(L.text("每 \(m) 分钟")).tag(m) }
            }
            .labelsHidden().fixedSize()
        case .hours:
            Picker(L.text("小时"), selection: $hours) {
                ForEach(LoopSchedule.hourChoices, id: \.self) { h in Text(h == 1 ? L.text("每小时") : L.text("每 \(h) 小时")).tag(h) }
            }
            .labelsHidden().fixedSize()
        case .weekly:
            Picker(L.text("星期"), selection: $weekday) {
                ForEach([1, 2, 3, 4, 5, 6, 0], id: \.self) { d in Text(LoopSchedule.weekday(d)).tag(d) }
            }
            .labelsHidden().fixedSize()
            timePicker
        case .monthly:
            Picker(L.text("日"), selection: $monthDay) {
                ForEach(1...31, id: \.self) { d in Text(L.text("\(d) 日")).tag(d) }
            }
            .labelsHidden().fixedSize()
            timePicker
        case .cron:
            TextField(L.text("分 时 日 月 星期"), text: $cronText)
                .font(.system(.body, design: .monospaced)).frame(width: 220)
        case .daily, .weekdays:
            timePicker
        }
    }

    /// The schedule the form says.
    private var schedule: LoopSchedule { schedule(shape) }

    /// The schedule the form says in one shape.
    private func schedule(_ shape: LoopSchedule.Kind) -> LoopSchedule {
        let (h, m) = (hour, minute)
        switch shape {
        case .minutes: return .minutes(minutes)
        case .hours: return .hours(hours)
        case .weekdays: return .weekdays(hour: h, minute: m)
        case .weekly: return .weekly(day: weekday, hour: h, minute: m)
        case .monthly: return .monthly(day: monthDay, hour: h, minute: m)
        case .cron: return .cron(cronText.trimmingCharacters(in: .whitespaces))
        case .daily: return .daily(hour: h, minute: m)
        }
    }

    /// The form set from the Loop it edits.
    private func load() {
        name = original["name"].str
        prompt = original["prompt"].str
        guard let cron = original["schedule"]["cron"].string else { scheduled = false; return }
        // The shape the server reads the expression as (`scheduleShape`).
        let s = original["scheduleShape"]
        cronText = cron.split(separator: " ").joined(separator: " ")
        shape = LoopSchedule.Kind(rawValue: s["kind"].str) ?? .cron
        minutes = s["minutes"].int ?? minutes
        hours = s["hours"].int ?? hours
        hour = s["hour"].int ?? hour
        minute = s["minute"].int ?? minute
        if shape == .weekly { weekday = s["day"].int ?? weekday }
        if shape == .monthly { monthDay = s["day"].int ?? monthDay }
    }

    /// Ask the server when the schedule comes round, a moment after the person stops changing it.
    private func check() async {
        guard scheduled else { (upcoming, problem) = ("", nil); return }
        let cron = schedule.cron
        if cron.isEmpty { (upcoming, problem) = ("", L.text("写一条 5 段的 cron 表达式：分 时 日 月 星期")); return }
        let (next, error) = await loops.preview(cron: cron)
        if Task.isCancelled { return }
        (upcoming, problem) = (next, error)
    }

    private var scheduleNote: String {
        scheduled
            ? L.text("按 Janus 的时区（\(store.timeZone?["using"].string ?? NSTimeZone.default.identifier)），在设置 › 通用里改。上次没干完就顺延；Mac 睡着错过的，醒来补一次。它也能自己约个时间再来，值班页会写明。")
            : L.text("只在你点「现在开工」或回答它时开工；它也能自己约一次，值班页会写明。")
    }

    /// Edits not saved yet, so Cancel and Esc ask before throwing them away.
    private var dirty: Bool { initial.map { $0 != snapshot } ?? false }
    private var snapshot: [String] { [name, prompt, scheduled ? schedule.cron : ""] }
    @Local private var initial: [String]?

    package init(store: AppStore, loops: LoopsStore, original: JSON) {
        self.store = store
        self.loops = loops
        self.original = original
    }

    /// Why it can't be saved yet, for the main action's hover help.
    private var invalidReason: String {
        prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? L.text("先写要它做什么") : (problem ?? L.text("时间表还没读出来"))
    }

    private var valid: Bool {
        !prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && (!scheduled || (problem == nil && !upcoming.isEmpty))
    }

    private func save(wakeNow: Bool) {
        let when: JSON = scheduled ? ["cron": JSON(schedule.cron)] : .null
        let body: JSON = ["name": JSON(name), "prompt": JSON(prompt), "schedule": when, "wakeNow": JSON(wakeNow)]
        $saving.run {
            if await loops.saveLoop(original, body) { dismiss() }
        }
    }
}

/// A Loop's page: what it is and does now, its session (the same conversation card as a chat:
/// talk to it any time, which does not change when it wakes), and what it dispatched.
// @project-doc docs/architecture/20261206-macos_screens.md#loops_page
package struct LoopView: View {
    let run: RecordModel
    let loops: LoopsStore

    package init(run: RecordModel, loops: LoopsStore) {
        self.run = run
        self.loops = loops
    }

    package var body: some View {
        let st = run.shown
        let loop = loops.loop(ofRun: run.id) ?? .null
        let info = st.session(.member("lead"))
        let (phase, tone) = LoopText.phase(loop)
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .center, spacing: 10) {
                LoopBadge(size: 34)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 8) {
                        Text(loop["title"].string ?? st.run.goal).font(.display(.title3))
                        Pill(phase, tone)
                    }
                    Text(verbatim: [LoopText.schedule(loop), run.who("lead").name,
                                    L.text("开工 \(loop["status"]["wakes"].int ?? 0) 次"),
                                    L.text("派出 \(LoopText.dispatchedCount(loop)) 个任务")].joined(separator: " · "))
                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    if let asked = LoopText.asked(loop) {
                        Text(asked).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                    }
                }
                Spacer()
                Button(L.text("现在开工")) { Task { await loops.loopAction(loop, .wake) } }
                    .disabled(!loop["canWake"].truthy)
                    .help(L.text("不等时间表，叫它现在就干一次活"))
                if LoopState.of(loop) == .paused {
                    Button(L.text("继续")) { Task { await loops.loopAction(loop, .resume) } }
                } else {
                    Button(L.text("暂停")) { Task { await loops.loopAction(loop, .pause) } }
                        .help(L.text("停下它的时间表；暂停时仍可以叫它开工"))
                }
                MoreMenu(label: L.text("值班操作")) {
                    Button(L.text("编辑…")) { loops.editingLoop = loop }
                    Divider()
                    Button(L.text("删除值班…"), role: .destructive) { Task { await loops.deleteLoop(loop) } }
                }
            }
            if loop["status"]["watchesFiles"] == .bool(false) {
                Note(text: L.text("不是 Git 仓库：值班直接改你的目录，Janus 看不出它改了什么，也就没法提醒你。"), tone: .amber)
            }
            if st.run.status == .failed, let p = st.run.problem {
                Yielding { ProblemNote(problem: p.within(L.text("会话已结束，下次开工时再接上")), store: run.store) }
            }
            HStack(alignment: .top, spacing: 14) {
                SessionCard(run: run, st: st, title: loop["title"].str, info: info, target: .member("lead"))
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                // One scroll for the whole column: a request with a long diff scrolls with the
                // dispatched runs instead of pushing the page past the window.
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        // Its questions are answered here, with the same cards as the inbox.
                        PendingSection(run: run, st: st)
                        Text(L.text("派出的任务")).font(.headline)
                        if run.loopDispatched.isEmpty {
                            EmptyNote(L.text("还没有派出过任务"))
                        } else {
                            VStack(alignment: .leading, spacing: 2) {
                                ForEach(run.loopDispatched, id: \.self) { r in
                                    let (l, t) = runLabel(r)
                                    Button { run.store.open(.run(r["id"].str)) } label: {
                                        VStack(alignment: .leading, spacing: 3) {
                                            Text(r["title"].str).lineLimit(2).multilineTextAlignment(.leading)
                                            HStack(spacing: 6) {
                                                Text(r["dispatchKey"].str).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                                Spacer()
                                                Pill(l, t)
                                            }
                                        }
                                        .padding(8).contentShape(Rectangle()).hoverable(Radius.control)
                                    }
                                    .buttonStyle(.plain)
                                    .help(r["sourceUrl"].string ?? "")
                                }
                                if let next = run.loopMore {
                                    Button(L.text("更早的任务…")) {
                                        Task {
                                            guard let page = await loops.dispatched(by: loop["id"].str, before: next) else { return }
                                            run.loopDispatched += page.runs
                                            run.loopMore = page.next
                                        }
                                    }
                                    .buttonStyle(.link).padding(8)
                                }
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .topLeading)
                }
                .scrollBounceBehavior(.basedOnSize)
                .frame(width: 280, alignment: .topLeading)
            }
            .frame(maxHeight: .infinity)
        }
        .padding(20)
        .frame(maxWidth: 1200, maxHeight: .infinity, alignment: .topLeading)
        .frame(maxWidth: .infinity)
        // Its counts change with every dispatch and every change of a dispatched run's status.
        .task(id: [loop["id"], loop["status"]["dispatched"]]) {
            guard let page = await loops.dispatched(by: loop["id"].str) else { return }
            (run.loopDispatched, run.loopMore) = (page.runs, page.next)
        }
    }
}

/// What waits on the person in a Loop's session, each with its card.
struct PendingSection: View {
    let run: RecordModel
    let st: Served.Record

    var body: some View {
        let pending = st.cards
        // Nothing to do shows nothing; the toolbar's 工作台 count says the same.
        if !pending.isEmpty {
            SectionTitle(title: L.text("待处理"), waiting: pending.count)
            ForEach(pending, id: \.seq) { card in RequestCard(run: run, st: st, card: card) }
        }
    }
}

/// A Loop's own mark, wherever the Loop itself is shown (its row, its page): a tinted tile, so
/// it reads apart from what waits on the person and from the goals it dispatched.
struct LoopBadge: View {
    var size: CGFloat = 24

    var body: some View { IconTile(symbol: "clock.arrow.circlepath", tint: Tone.violet.color, size: size) }
}
