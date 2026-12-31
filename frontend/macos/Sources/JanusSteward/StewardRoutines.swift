import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

// What the person asked the steward once to write from then on, a routine in the code: what it proposes,
// how it is written, the draft in the conversation and the form that changes it. Its place is the briefs page
// (`StewardBriefs`), where it goes by its name.

/// What the steward proposes to write, or a change of it, as it understood it: the person reads when,
/// what it looks at and what it writes, and agrees or not. To have it another way they say so.
struct RoutineProposal: View {
    /// On a card of its own, or as what the briefs page shows, with its name unless that is over it.
    enum Place { case card, named, unnamed }

    let steward: StewardStore
    /// A row of `routines.proposals`.
    let proposal: JSON
    var page = Place.card

    var body: some View {
        let n = proposal["n"].int ?? 0, name = proposal["name"].str
        let words = VStack(alignment: .leading, spacing: 10) {
            if page == .card {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(name).font(.strong).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
                    if let changes = proposal["changes"].string { Text(changes).font(.note).foregroundStyle(Color.dim) }
                }
            } else {
                VStack(alignment: .leading, spacing: 4) {
                    if page == .named { Text(name).font(.paneTitle).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader) }
                    Text(verbatim: [L.text("管家提议的，你同意才开始"), proposal["changes"].string].compactMap(\.self).joined(separator: " · "))
                        .font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                }
            }
            RoutineTerms(routine: proposal)
            HStack(spacing: 8) {
                AsyncButton(L.text("同意")) { await steward.actOnRoutine(n, .agree) }.buttonStyle(.primary)
                AsyncButton(L.text("不要")) { await steward.actOnRoutine(n, .decline) }.buttonStyle(.fill)
                Button(L.text("要改，跟它说")) { steward.write(L.text("关于「\(name)」：")) }.buttonStyle(.textLink).font(.note)
            }
            .controlSize(.small)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        if page == .card {
            words.padding(.horizontal, 16).padding(.vertical, 14).background(Color.youGround, in: RoundedRectangle(cornerRadius: Radius.pane))
        } else {
            words
        }
    }
}

/// When a routine is written, what it looks at and what it writes.
struct RoutineTerms: View {
    let routine: JSON

    var body: some View {
        let next = routine["next"].string.map { L.text("\(routine["when"].str)，\($0)") }
        Labelled(rows: [(L.text("什么时候"), next ?? routine["when"].str),
                        (L.text("看什么"), routine["look"].str),
                        (L.text("写成"), routine["deliver"].str)])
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

/// A draft in the conversation: when it was written and its name, which opens it on the briefs page while
/// it is still written, and the draft.
struct RoutineDraftCard: View {
    let steward: StewardStore
    let message: JSON

    var body: some View {
        let parts = message["parts"], name = parts["title"].str
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                StewardFace(size: 20)
                Text(verbatim: "\(parts["when"].str) ·").fixedSize()
                if let n = parts["routine"].int {
                    Button(name) { Task { await steward.openRoutine(n, draft: message["id"].str) } }.buttonStyle(.textLink)
                        .help(L.text("打开这一份"))
                } else {
                    Text(name)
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
        let start = RoutineDraft(original, offered: steward.view?["routines"]["sources"].array.map { $0["id"].str } ?? [])
        _draft = Local(wrappedValue: start)
        _initial = Local(wrappedValue: start)
    }

    private static let often: [ClockSchedule.Kind?] = [.minutes, .hours, .daily, .weekdays, .weekly, .monthly, .cron]

    package var body: some View {
        let routines = steward.view?["routines"] ?? .null
        SheetLayout(title: L.text("修改「\(original["name"].str)」"), subtitle: routines["note"].str) {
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
                FormField(L.text("写成")) {
                    TextArea(text: $draft.deliver, minHeight: 76, maxHeight: 200, label: L.text("写成"))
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
        case .items: draft.sourcesHint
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
