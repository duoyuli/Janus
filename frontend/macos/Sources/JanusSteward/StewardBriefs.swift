import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import SwiftUI

/// 简报: what the steward writes for the person, the daily brief and what they asked for besides (the
/// routines), and beside the list the one picked, all laid out alike: its name, when it is written and
/// whether, the latest few days, then what it says. What it proposes to write waits in the same list. With
/// little room the list is a choice at the top. Every row and word is the server's (`briefRows`).
struct StewardBriefs: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON
    /// The panel lies over the conversation, which is out of sight.
    let over: Bool
    @Local private var room: CGFloat?
    @Local private var choosing = false
    @Local private var chooserID = UUID()

    /// The list stands beside what is picked from this width on.
    static let beside: CGFloat = 560

    var body: some View {
        let rows = view["briefRows"].array, picked = steward.stewardPanels.brief
        Group {
            if let room, room >= Self.beside {
                ListBeside { list(rows) } content: { shown(rows, named: true).id(picked) }
            } else if let room {
                VStack(alignment: .leading, spacing: 14) {
                    chooser(rows, width: room)
                    shown(rows, named: false).id(picked)
                }
            } else {
                Color.clear.frame(height: 1)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { room = $0 }
        .task(id: steward.briefToSee) { await steward.seeBrief(front: store.services.notifier.front) }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            Task { await steward.seeBrief(front: true) }
        }
    }

    // MARK: The list

    private func list(_ rows: [JSON]) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            ForEach(rows.filter { BriefPick(row: $0) == .daily }, id: \.["name"].str, content: row)
            Rectangle().fill(Color.line).frame(height: 1).padding(.horizontal, 8).padding(.vertical, 10)
            // Quieter than the names under it: it only says what they are.
            Text(L.text("你另外让它写的")).font(.fine).foregroundStyle(Color.faint).accessibilityAddTraits(.isHeader)
                .padding(.horizontal, 8).padding(.bottom, 4)
            ForEach(rows.filter { BriefPick(row: $0) != .daily }, id: \.["n"].int, content: row)
            let on = steward.stewardPanels.brief == .add
            Button {
                choosing = false
                steward.addBrief(over: over)
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "plus").font(.icon(.mini, .semibold)).accessibilityHidden(true)
                    Text(L.text("再加一份")).font(.note)
                }
                .foregroundStyle(on ? Color.ink : .dim)
                .padding(.horizontal, 8).frame(maxWidth: .infinity, minHeight: 32, alignment: .leading).pickedRow(on)
            }
            .buttonStyle(.plain)
            .hoverable(Radius.control)
            .accessibilityAddTraits(on ? .isSelected : [])
        }
    }

    private func row(_ r: JSON) -> some View {
        BriefRow(row: r, picked: BriefPick(row: r) == steward.stewardPanels.brief) {
            choosing = false
            Task { await steward.openBrief(BriefPick(row: r)) }
        }
    }

    /// The list as one choice: what is picked, and whether anything else in the list waits or is new.
    private func chooser(_ rows: [JSON], width: CGFloat) -> some View {
        let picked = steward.stewardPanels.brief
        let current = rows.first { BriefPick(row: $0) == picked }
        let others = rows.filter { BriefPick(row: $0) != picked }
        let asking = others.count { BriefKind.of($0) == .proposal }, fresh = others.count { $0["fresh"].truthy }
        return Button { choosing = true } label: {
            HStack(spacing: 8) {
                if let current { BriefLines(row: current) } else { Text(L.text("再加一份")).font(.strong) }
                Spacer(minLength: 6)
                if asking > 0 {
                    Text(L.text("另有 \(asking) 份等你同意")).foregroundStyle(Color.you).fixedSize()
                } else if fresh > 0 {
                    Text(L.text("另有 \(fresh) 份新的")).foregroundStyle(Color.accent).fixedSize()
                }
                Image(systemName: "chevron.down").font(.icon(.mini, .semibold)).foregroundStyle(Color.faint)
            }
            .font(.fine.weight(.medium))
            .padding(.horizontal, 12).padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .overlay(RoundedRectangle(cornerRadius: Radius.field).strokeBorder(Color.line2))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.field)
        .accessibilityLabel(L.text("看哪一份"))
        .accessibilityValue([current?["name"].str ?? L.text("再加一份"), current?["line"].str ?? ""].filter { !$0.isEmpty }.joined(separator: L.text("，")))
        .probedButton(L.text("看哪一份"), id: chooserID) { choosing = true }
        .popover(isPresented: $choosing, width: min(max(width, 260), 420), height: rows.count > 9 ? 460 : nil) { list(rows) }
    }

    // MARK: What is picked

    @ViewBuilder private func shown(_ rows: [JSON], named: Bool) -> some View {
        let picked = steward.stewardPanels.brief
        if picked == .add {
            AddBrief(steward: steward, add: view["routines"]["add"], over: over)
        } else if let row = rows.first(where: { BriefPick(row: $0) == picked }) {
            switch BriefKind.of(row) {
            case .daily: DailyBrief(store: store, steward: steward, view: view, row: row, named: named)
            case .proposal:
                if let p = view["routines"]["proposals"].array.first(where: { $0["n"] == row["n"] }) {
                    RoutineProposal(steward: steward, proposal: p, page: named ? .named : .unnamed)
                }
            case .routine:
                if let r = view["routines"]["list"].array.first(where: { $0["n"] == row["n"] }) {
                    RoutineDrafts(store: store, steward: steward, routine: r, row: row, named: named)
                }
            case nil: EmptyView()
            }
        }
    }
}

/// One of the list: its name, and under it when it is written or how it stands.
private struct BriefRow: View {
    /// A row of `briefRows`.
    let row: JSON
    let picked: Bool
    let open: () -> Void
    @Local private var id = UUID()

    var body: some View {
        let name = row["name"].str, line = row["line"].str, fresh = row["fresh"].truthy
        Button(action: open) {
            BriefLines(row: row, listed: true, picked: picked)
                .padding(.horizontal, 8).padding(.vertical, 6)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(BriefKind.of(row) == .proposal && !picked ? Color.youGround : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
                .pickedRow(picked)
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        .help(name)
        .accessibilityLabel([name, line, fresh ? L.text("新") : ""].filter { !$0.isEmpty }.joined(separator: L.text("，")))
        .accessibilityAddTraits(picked ? .isSelected : [])
        .probedButton(name, id: id, action: open)
    }
}

/// What a brief is called, and under it when it is written or how it stands: the person's colour where
/// it wants them.
private struct BriefLines: View {
    /// A row of `briefRows`.
    let row: JSON
    /// In the list: the name on one line, with the mark of a new one.
    var listed = false
    var picked = false

    var body: some View {
        let wanted = BriefKind.of(row) == .proposal || row["failed"].truthy
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 5) {
                Text(row["name"].str).font(.strong).foregroundStyle(row["on"].truthy ? Color.ink : .dim)
                    .lineLimit(listed ? 1 : nil).fixedSize(horizontal: false, vertical: true)
                if listed {
                    Spacer(minLength: 0)
                    if row["fresh"].truthy { Text(L.text("新")).font(.fine.weight(.medium)).foregroundStyle(Color.accent).fixedSize() }
                }
            }
            Text(row["line"].str).font(.fine).foregroundStyle(wanted ? Color.you : .faint(on: picked))
                .lineLimit(2).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// How the person asks for another: in the conversation, in a sentence.
private struct AddBrief: View {
    let steward: StewardStore
    /// `routines.add`.
    let add: JSON
    let over: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(add["title"].str).font(.paneTitle).accessibilityAddTraits(.isHeader)
                Text(add["note"].str).foregroundStyle(Color.dim)
            }
            .fixedSize(horizontal: false, vertical: true)
            VStack(alignment: .leading, spacing: 8) {
                ForEach(add["examples"].strings, id: \.self) { e in
                    Button { steward.write(e) } label: { Text(e).multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true) }
                        .buttonStyle(.line).controlSize(.small)
                }
            }
            if over { Button(L.text("去对话里说")) { steward.stewardPanels.write() }.buttonStyle(.primary) }
        }
    }
}

/// The top of a brief, the same for each: its name (`named`, unless it is said over it), when it is
/// written, which opens to change it, whether it is, and what else can be done with it.
private struct BriefHead<When: View, More: View>: View {
    let row: JSON
    let named: Bool
    let turn: (Bool) async -> Void
    @ViewBuilder let when: When
    @ViewBuilder let more: More

    var body: some View {
        let name = row["name"].str
        VStack(alignment: .leading, spacing: 10) {
            FlowLayout(spacing: 12, lines: 4) {
                if named { Text(name).font(.paneTitle).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader) }
                HStack(spacing: 8) {
                    when
                    Toggle(L.text("按时写「\(name)」"), isOn: Binding(get: { row["on"].truthy }, set: { on in Task { await turn(on) } }))
                    more
                }
            }
            if let text = row["note"]["text"].string {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    if row["note"]["busy"].truthy { ProgressView().controlSize(.mini) }
                    Text(text).foregroundStyle(row["note"]["ok"].truthy ? Color.dim : .you).selectable().fixedSize(horizontal: false, vertical: true)
                }
                .font(.note)
            }
        }
    }
}

/// The days there are of a brief: the latest few to switch between, the older ones in a list.
private struct BriefDays: View {
    /// Each with `id`, `day` and `weekday`, newest first.
    let days: [JSON]
    let shown: String
    let pick: (String) -> Void
    private static let near = 3

    var body: some View {
        let near = days.prefix(Self.near).map { $0["id"].str }, older = days.dropFirst(Self.near)
        FlowLayout(spacing: 6) {
            Segmented(near, selection: Binding(get: { shown }, set: pick), label: L.text("哪天的")) { id in
                days.first { $0["id"].str == id }?["day"].str ?? ""
            }
            if !older.isEmpty {
                Choice(label: L.text("更早的"), choices: older.map { ($0["id"].str, "\($0["day"].str) \($0["weekday"].str)") },
                       picked: shown, none: L.text("更早"), pick: pick)
            }
        }
    }
}

/// What a brief says, under when it was written and why.
private struct BriefWords: View {
    let meta: String
    var detail = ""
    let text: String

    var body: some View {
        // The line on top is about what follows, not the start of it: further off than the parts of it
        // are from each other.
        VStack(alignment: .leading, spacing: 18) {
            Text(meta).font(.note).foregroundStyle(Color.faint).selectable().fixedSize(horizontal: false, vertical: true).help(detail)
            MarkdownText(text: text)
        }
    }
}

/// A line that opens to what it counts or explains.
private struct BriefFold<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content
    @Local private var open = false
    @Local private var id = UUID()

    var body: some View {
        let toggle = { withAnimation(Motion.quick) { open.toggle() } }
        VStack(alignment: .leading, spacing: 8) {
            FoldButton(open: open, action: toggle) { Text(title).foregroundStyle(Color.dim).padding(.trailing, 6) }
                .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                .probedButton(title, id: id, action: toggle)
            if open { content }
        }
        .padding(.top, 6)
    }
}

/// The daily brief: beside what each has, where else it goes, what Janus lists under it for the person to
/// act on, and what came of it since. Each is kept until the person deletes it.
private struct DailyBrief: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON
    let row: JSON
    let named: Bool

    var body: some View {
        let briefs = view["briefs"].array, b = view["brief"]
        VStack(alignment: .leading, spacing: 14) {
            BriefHead(row: row, named: named) { on in
                await steward.setStewardBrief(on: on)
            } when: {
                StewardSchedule(store: store, steward: steward, setup: view["setup"], when: row["when"].str)
            } more: {
                EmptyView()
            }
            if briefs.isEmpty {
                if row["note"].isNull { EmptyNote(view["noBrief"].str) }
                write
            } else {
                BriefDays(days: briefs, shown: b["id"].str) { id in Task { await steward.showStewardBrief(id) } }
                brief(b)
            }
        }
    }

    private func brief(_ b: JSON) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            BriefWords(meta: b["meta"].str, detail: b["metaDetail"].str, text: b["text"].str)
            if let result = b["result"].string { Text(result).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
            HStack(spacing: 8) {
                Button(L.text("就这份问它")) { steward.write(L.text("关于\(b["title"].str)：")) }.buttonStyle(.line)
                write
                Button(L.text("删除")) { drop(b) }.buttonStyle(.line)
            }
            listed(b)
            since(b["after"].strings)
        }
    }

    private func since(_ lines: [String]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            BlockTitle(L.text("那天之后"))
            if lines.isEmpty { EmptyNote(L.text("之后还没有别的动静。")) }
            ForEach(lines, id: \.self) { Text($0).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
        }
        .padding(.top, 14)
    }

    private var write: some View {
        AsyncButton(L.text("现在写一份"), busy: L.text("正在写…")) {
            await steward.showStewardBrief(nil)
            await steward.stewardBrief()
        }
        .buttonStyle(.line)
        .disabled(!row["canWrite"].truthy)
        .help(L.text("先收一遍新内容，再写一份新的简报"))
    }

    /// What Janus lists under a brief, each only when it has something: the follow-ups that can be
    /// passed on and the suggestions on what the person wrote (on the latest), and, once opened, what
    /// changed in the wiki meanwhile.
    @ViewBuilder private func listed(_ b: JSON) -> some View {
        let send = b["send"].array, review = b["review"].array
        if !send.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                BlockTitle(L.text("可以派出去的"))
                ForEach(send, id: \.["id"].str) { FollowUpRow(store: store, steward: steward, row: $0) }
            }
            .padding(.top, 14)
        }
        if !review.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                BlockTitle(L.text("要你看一眼的"), waiting: review.count)
                ForEach(review, id: \.["id"].str) { WikiSuggestion(steward: steward, suggestion: $0) }
            }
            .padding(.top, 14)
        }
        if let line = b["changesLine"].string {
            BriefFold(title: line) {
                LazyVStack(alignment: .leading, spacing: 0) { ForEach(b["changes"].array, id: \.["commit"].str, content: change) }
            }
        }
    }

    private func change(_ c: JSON) -> some View {
        Line {
            TwoLines(c["line"].str, "\(c["who"].str) · \(c["at"].str)")
        } trail: {
            if let page = c["page"].string {
                Button(L.text("看")) { Task { await steward.openWikiPage(page) } }.buttonStyle(.textLink).foregroundStyle(Color.faint)
                    .help(L.text("打开 Wiki 里的这一页"))
            }
        }
    }

    private func drop(_ b: JSON) {
        guard confirm(L.text("删除「\(b["title"].str)」？"), L.text("删了就找不回来；今天的删了，今天也不会再写一份。"), ok: L.text("删除")) else { return }
        Task { await steward.dropStewardBrief(b["id"].str) }
    }
}

/// What the person asked for besides the daily brief: as that is, and at the end how it is written.
private struct RoutineDrafts: View {
    let store: AppStore
    let steward: StewardStore
    /// Its row of `routines.list`, and of `briefRows`.
    let routine: JSON
    let row: JSON
    let named: Bool

    private var n: Int { routine["n"].int ?? 0 }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            BriefHead(row: row, named: named) { on in
                await steward.actOnRoutine(n, on ? .resume : .pause)
            } when: {
                Button(action: edit) { Picked(row["when"].str) }.buttonStyle(.option).help(L.text("修改什么时候写、看什么、写成什么样"))
            } more: {
                MoreMenu {
                    Button(L.text("修改…"), action: edit)
                    Divider()
                    Button(L.text("删除"), action: delete)
                }
            }
            LoadableView(state: steward.drafts(of: n), style: .note, store: store, retry: { await steward.loadRoutineDrafts() }) { d in
                VStack(alignment: .leading, spacing: 14) {
                    let draft = d["draft"], id = draft["id"].str
                    if !draft.isNull {
                        BriefDays(days: d["days"].array, shown: id) { day in Task { await steward.openRoutine(n, draft: day) } }
                        BriefWords(meta: draft["meta"].str, text: draft["text"].str)
                    }
                    HStack(spacing: 8) {
                        if !draft.isNull { Button(L.text("就这份问它")) { steward.write(L.text("关于\(draft["title"].str)：")) } }
                        AsyncButton(L.text("现在写一份")) { await steward.actOnRoutine(n, .run) }.disabled(!row["canWrite"].truthy)
                    }
                    .buttonStyle(.line)
                }
            }
            BriefFold(title: L.text("它怎么写")) { RoutineTerms(routine: routine) }
        }
    }

    private func edit() { steward.stewardRoutine = routine }

    private func delete() {
        if confirm(L.text("删除「\(routine["name"].str)」？"), L.text("以后不再写，写过的也不再显示。已经放进对话的草稿留着。"), ok: L.text("删除")) {
            Task { await steward.actOnRoutine(n, .delete) }
        }
    }
}

/// When the daily brief is written: its time (the server's words), which opens into the time and where
/// else each brief goes.
private struct StewardSchedule: View {
    let store: AppStore
    let steward: StewardStore
    /// The view's `setup`: `briefAt` (`HH:MM`) and `briefTo` (a row per channel, with the settings
    /// field that saves it).
    let setup: JSON
    let when: String
    @Local private var hour = 8
    @Local private var minute = 30
    @Local private var to: [String: Bool] = [:]
    @Local private var saving = false

    var body: some View {
        let open = Binding(get: { steward.stewardPanels.scheduleOpen }, set: { steward.stewardPanels.scheduleOpen = $0 })
        Button { open.wrappedValue = true } label: { Picked(when) }
            .buttonStyle(.option)
            .help(L.text("什么时候写，还发到哪里"))
            .popover(isPresented: open, width: Popover.width) { form }
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(L.text("每天几点写")).font(.strong)
                Spacer(minLength: 12)
                TimeFields(hour: $hour, minute: $minute)
            }
            Text(L.text("按 Janus 的时区（\(store.timeZone?["using"].string ?? NSTimeZone.default.identifier)）")).font(.note).foregroundStyle(Color.faint)
            ForEach(setup["briefTo"].array, id: \.["field"].str) { c in
                let field = c["field"].str
                HStack(alignment: .center, spacing: 12) {
                    TwoLines(L.text("也发到\(c["label"].str)"), c["note"].str)
                    Spacer(minLength: 0)
                    Toggle(c["label"].str, isOn: Binding(get: { to[field] ?? false }, set: { to[field] = $0 })).disabled(!c["enabled"].truthy)
                }
            }
            HStack(spacing: 8) {
                Spacer(minLength: 0)
                Button(L.text("取消")) { steward.stewardPanels.scheduleOpen = false }.buttonStyle(.fill).keyboardShortcut(.cancelAction)
                Button(L.text("保存")) { save() }.buttonStyle(.primary).keyboardShortcut(.defaultAction).disabled(saving)
            }
        }
        .onAppear(perform: reset)
    }

    private func reset() {
        to = Dictionary(uniqueKeysWithValues: setup["briefTo"].array.map { ($0["field"].str, $0["on"].truthy) })
        let parts = setup["briefAt"].str.split(separator: ":").compactMap { Int($0) }
        if parts.count == 2 { (hour, minute) = (parts[0], parts[1]) }
    }

    private func save() {
        $saving.run {
            if await steward.setStewardBrief(at: String(format: "%02d:%02d", hour, minute), to: to) { steward.stewardPanels.scheduleOpen = false }
        }
    }
}
