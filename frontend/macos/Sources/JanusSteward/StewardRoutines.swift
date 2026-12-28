import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// 例行: what the person asked the steward once to do from then on. The proposals waiting first,
/// then each routine with when it is done, what came of the last time, and once opened what it
/// looks at, what it writes and its history (`routines` of the view).
struct StewardRoutines: View {
    let store: AppStore
    let steward: StewardStore
    let routines: JSON

    var body: some View {
        let list = routines["list"].array, proposals = routines["proposals"].array
        if !proposals.isEmpty {
            BlockTitle(L.text("等你同意"), waiting: proposals.count).padding(.bottom, 6)
            VStack(spacing: 10) {
                ForEach(proposals, id: \.["n"].int) { RoutineProposal(steward: steward, proposal: $0) }
            }
            .padding(.bottom, 26)
        }
        BlockTitle(L.text("例行")) {
            IconButton(symbol: "questionmark.circle", label: L.text("例行怎么用"), size: .regular, help: routines["note"].str) {}
        }
        .padding(.bottom, 6)
        if list.isEmpty { EmptyNote(routines["empty"].str) }
        ForEach(list, id: \.["n"].int) { RoutineRow(store: store, steward: steward, routine: $0) }
    }
}

/// A routine the steward proposed, or a change of one, as it understood it: the person reads when,
/// what it looks at and what it writes, and agrees or not. To have it another way they say so.
struct RoutineProposal: View {
    let steward: StewardStore
    /// A row of `routines.proposals`.
    let proposal: JSON

    var body: some View {
        let n = proposal["n"].int ?? 0
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(L.text("例行提议 \(n)：\(proposal["name"].str)")).font(.strong).fixedSize(horizontal: false, vertical: true)
                if let changes = proposal["changes"].string { Text(changes).font(.note).foregroundStyle(Color.dim) }
            }
            RoutineTerms(routine: proposal)
            HStack(spacing: 8) {
                AsyncButton(L.text("同意")) { await steward.actOnRoutine(n, .agree) }.buttonStyle(.primary)
                AsyncButton(L.text("不要")) { await steward.actOnRoutine(n, .decline) }.buttonStyle(.fill)
                Button(L.text("要改，跟它说")) { steward.write(L.text("例行提议 \(n)：")) }.buttonStyle(.textLink).font(.note)
            }
            .controlSize(.small)
        }
        .padding(.horizontal, 16).padding(.vertical, 14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.youGround, in: RoundedRectangle(cornerRadius: Radius.pane))
    }
}

/// When a routine is done, what it looks at and what it writes.
private struct RoutineTerms: View {
    let routine: JSON

    var body: some View {
        let next = routine["next"].string.map { L.text("\(routine["when"].str)，\($0)") }
        Labelled(rows: [(L.text("什么时候"), next ?? routine["when"].str),
                        (L.text("看什么"), routine["look"].str),
                        (L.text("交什么"), routine["deliver"].str)])
    }
}

private struct RoutineRow: View {
    let store: AppStore
    let steward: StewardStore
    /// A row of `routines.list`.
    let routine: JSON

    private var n: Int { routine["n"].int ?? 0 }

    var body: some View {
        let open = steward.stewardPanels.routinesOpen.contains(n)
        let paused = RoutineState.of(routine) == .paused
        Line { Task { await steward.toggleRoutine(n) } } content: {
            VStack(alignment: .leading, spacing: 1) {
                TwoLines(routine["name"].str, [routine["when"].string, routine["next"].string].compactMap(\.self).joined(separator: " · "))
                if let last = routine["last"]["text"].string {
                    Text(last).font(.note).foregroundStyle(routine["last"]["ok"].truthy ? Color.faint : .you)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        } trail: {
            if let doing = routine["doing"].string {
                Text(doing).font(.note).foregroundStyle(Color.dim)
            } else {
                AsyncButton(L.text("现在做一次")) { await steward.actOnRoutine(n, .run) }.buttonStyle(.line).controlSize(.small)
            }
            MoreMenu {
                Button(L.text("修改…")) { steward.stewardRoutine = routine }
                Button(paused ? L.text("恢复例行") : L.text("暂停")) { Task { await steward.actOnRoutine(n, paused ? .resume : .pause) } }
                Button(L.text("删除")) { delete() }
            }
        }
        .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
        if open { opened.padding(.horizontal, 8).padding(.top, 4).padding(.bottom, 16) }
    }

    private func delete() {
        if confirm(L.text("删除例行「\(routine["name"].str)」？"), L.text("以后不再做，它的历史也不再显示。已经放进对话的草稿留着。"), ok: L.text("删除")) {
            Task { await steward.actOnRoutine(n, .delete) }
        }
    }

    private var opened: some View {
        VStack(alignment: .leading, spacing: 14) {
            RoutineTerms(routine: routine)
            if let history = steward.routineRuns[n] {
                VStack(alignment: .leading, spacing: 6) {
                    Text(L.text("做过的")).font(.note).foregroundStyle(Color.dim).accessibilityAddTraits(.isHeader)
                    if history["runs"].array.isEmpty { Text(history["empty"].str).font(.note).foregroundStyle(Color.faint) }
                    ForEach(history["runs"].array, id: \.["id"].str) { RoutineRunRow(run: $0) }
                }
            }
        }
    }
}

/// One time a routine was done: when, why then and what came of it; its draft opens under it.
private struct RoutineRunRow: View {
    let run: JSON
    @Local private var open = false

    var body: some View {
        let line = "\(run["at"].str) · \(run["how"].str) · \(run["text"].str)"
        VStack(alignment: .leading, spacing: 8) {
            if let draft = run["draft"].string {
                FoldButton(open: open) { withAnimation(Motion.quick) { open.toggle() } } label: { words(line) }
                    .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                if open { RoutineDraftText(text: draft) }
            } else {
                words(line)
            }
        }
    }

    private func words(_ line: String) -> some View {
        Text(line).font(.note).foregroundStyle(run["ok"].truthy ? Color.dim : .you).selectable().fixedSize(horizontal: false, vertical: true)
    }
}

/// A draft whole, on a ground of its own: words to take and use, not the steward speaking.
private struct RoutineDraftText: View {
    let text: String

    var body: some View {
        MarkdownText(text: text)
            .padding(.horizontal, 16).padding(.vertical, 14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
    }
}

/// A draft in the conversation: which routine wrote it, with a way to that routine, and the draft.
struct RoutineDraftCard: View {
    let steward: StewardStore
    let message: JSON

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                StewardFace(size: 20)
                if let n = message["parts"]["routine"].int {
                    Button(message["parts"]["title"].str) { Task { await steward.openRoutine(n) } }.buttonStyle(.textLink)
                        .help(L.text("打开这条例行"))
                }
            }
            .font(.note).foregroundStyle(Color.dim)
            RoutineDraftText(text: message["text"].str)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .help(message["at"].str)
    }
}

/// A routine changed by the person: its name, when it is done, what it looks at and what it writes.
/// It holds at once.
package struct StewardRoutineSheet: View {
    let store: AppStore
    let steward: StewardStore
    let original: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var draft: RoutineDraft
    @Local private var initial: RoutineDraft
    @Local private var checked = ScheduleCheck()
    @Local private var saving = false

    package init(store: AppStore, steward: StewardStore, original: JSON) {
        self.store = store
        self.steward = steward
        self.original = original
        var start = RoutineDraft(original)
        // A source taken away, or one only looked in, has no box here to leave it out with.
        let there = steward.view?["routines"]["sources"].array.map { $0["id"].str } ?? []
        start.sources.formIntersection(there)
        _draft = Local(wrappedValue: start)
        _initial = Local(wrappedValue: start)
    }

    private static let often: [ClockSchedule.Kind?] = [.minutes, .hours, .daily, .weekdays, .weekly, .monthly, .cron]

    package var body: some View {
        let routines = steward.view?["routines"] ?? .null
        SheetLayout(title: L.text("修改例行"), subtitle: routines["note"].str) {
            VStack(alignment: .leading, spacing: 18) {
                FormField(L.text("名字")) {
                    TextField(L.text("比如：周报"), text: $draft.name).field().accessibilityLabel(L.text("名字"))
                }
                FormField(L.text("什么时候"), hint: hint) {
                    Segmented(RoutineTrigger.allCases, selection: $draft.trigger, label: L.text("什么时候")) { t in
                        switch t {
                        case .schedule: L.text("按时间")
                        case .items: L.text("收进新内容时")
                        }
                    }
                    switch draft.trigger {
                    case .schedule:
                        ScheduleFields(draft: $draft.when, often: Self.often, none: "", checked: checked, minuteChoices: routines["minutes"].array.compactMap(\.int))
                    case .items:
                        sources(routines["sources"].array)
                        TextField(L.text("关键词，用逗号分开；有任何一个就算"), text: $draft.words).field().accessibilityLabel(L.text("关键词"))
                    }
                }
                FormField(L.text("看什么")) {
                    TextArea(text: $draft.look, minHeight: 76, maxHeight: 200, label: L.text("看什么"))
                }
                FormField(L.text("交什么")) {
                    TextArea(text: $draft.deliver, minHeight: 76, maxHeight: 200, label: L.text("交什么"))
                }
            }
        } footer: {
            let missing = draft.missing ?? (draft.trigger == .items ? nil : checked.missing)
            SheetActions(primary: L.text("保存"), dirty: draft != initial, busy: saving, disabled: missing != nil, help: missing ?? "") {
                $saving.run { if await steward.saveRoutine(original["n"].int ?? 0, draft.body) { dismiss() } }
            }
        }
        .frame(width: 620).frame(minHeight: 460, idealHeight: 640)
        .task(id: draft.when.schedule?.cron, debounce: .milliseconds(250)) {
            let said = await store.check(draft.when)
            if !Task.isCancelled { checked = said }
        }
    }

    private var hint: String {
        switch draft.trigger {
        case .schedule: L.text("按 \(store.scheduleZone) 的时间，在设置 › 通用里改。Mac 睡着错过的，醒来补一次。")
        case .items: L.text("管家归纳完新收进的内容后看一次，符合的一起处理。一个信息源都不选，就是任何信息源。")
        }
    }

    private func sources(_ all: [JSON]) -> some View {
        FlowLayout(spacing: 14) {
            ForEach(all, id: \.["id"].str) { s in
                let id = s["id"].str, on = draft.sources.contains(id)
                HStack(spacing: 7) {
                    CheckBox(on: on, label: s["label"].str) { if on { draft.sources.remove(id) } else { draft.sources.insert(id) } }
                    Text(s["label"].str)
                }
            }
        }
    }
}
