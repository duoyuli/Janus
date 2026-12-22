import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import SwiftUI

/// 简报: the latest few days to switch between and the older ones in a list, when the brief is
/// written, then the one picked: what it says, what Janus lists for the person to act on, and what
/// came of it since. Briefs are kept until the person deletes them.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_briefs
struct StewardBriefs: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON
    private static let near = 3

    var body: some View {
        let briefs = view["briefs"].array, b = view["brief"]
        FlowLayout(spacing: 8) {
            if !briefs.isEmpty { days(briefs, shown: b["id"].str) }
            StewardSchedule(store: store, steward: steward, setup: view["setup"])
        }
        .padding(.bottom, 14)
        if let working = view["working"].string {
            HStack(spacing: 8) {
                ProgressView().controlSize(.mini)
                Text(working).font(.note).foregroundStyle(Color.dim)
            }
            .padding(.bottom, 12)
        }
        if briefs.isEmpty {
            EmptyNote(view["noBrief"].str)
            write.padding(.top, 12)
        } else {
            brief(b)
        }
    }

    private func days(_ briefs: [JSON], shown: String) -> some View {
        let near = briefs.prefix(Self.near).map { $0["id"].str }, older = briefs.dropFirst(Self.near)
        let show = { (id: String) in _ = Task { await steward.showStewardBrief(id) } }
        return HStack(spacing: 6) {
            Segmented(near, selection: Binding(get: { shown }, set: show), label: L.text("哪天的简报")) { id in
                briefs.first { $0["id"].str == id }?["day"].str ?? ""
            }
            if !older.isEmpty {
                Choice(label: L.text("更早的简报"), choices: older.map { ($0["id"].str, "\($0["day"].str) \($0["weekday"].str)") },
                       picked: shown, none: L.text("更早"), pick: show)
            }
        }
    }

    private func brief(_ b: JSON) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            heading(b["title"].str, [b["meta"].str, b["sent"]["text"].str].filter { !$0.isEmpty })
            MarkdownText(text: b["text"].str)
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

    private func heading(_ title: String, _ facts: [String]) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).accessibilityAddTraits(.isHeader).font(.paneTitle)
            Text(verbatim: facts.joined(separator: L.text("，"))).font(.note).foregroundStyle(Color.faint)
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
        .disabled(view["working"].string != nil || view["sources"].array.isEmpty)
        .help(L.text("先收一遍新内容，再写一份新的简报"))
    }

    /// What Janus lists under a brief, each only when it has something: the follow-ups that can be
    /// passed on and the suggestions on what the person wrote (on the latest), and what changed in
    /// the wiki meanwhile.
    @ViewBuilder private func listed(_ b: JSON) -> some View {
        let send = b["send"].array, review = b["review"].array, changes = b["changes"].array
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
        if !changes.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                BlockTitle(L.text("Wiki 的变化"))
                ForEach(changes, id: \.["commit"].str) { c in
                    Line {
                        TwoLines(c["line"].str, "\(c["who"].str) · \(c["at"].str)")
                    } trail: {
                        if let page = c["page"].string {
                            Button(L.text("看")) { Task { await steward.openWikiPage(page) } }.buttonStyle(.textLink).foregroundStyle(Color.faint)
                                .help(L.text("打开 Wiki 里的这一页"))
                        }
                    }
                }
            }
            .padding(.top, 14)
        }
    }

    private func drop(_ b: JSON) {
        guard confirm(L.text("删除「\(b["title"].str)」？"), L.text("删了就找不回来；今天的删了，今天也不会再写一份。"), ok: L.text("删除")) else { return }
        Task { await steward.dropStewardBrief(b["id"].str) }
    }
}

/// When the brief is written each day: a switch, and beside it the time (the server's words), which
/// opens into the time and where else each brief goes.
private struct StewardSchedule: View {
    let store: AppStore
    let steward: StewardStore
    /// The view's `setup`: `briefAt` (`HH:MM`, or empty for none), `briefDefault` (the time it
    /// takes when switched back on), `briefLine`, and `briefTo` (a row per channel, with the settings
    /// field that saves it).
    let setup: JSON
    @Local private var hour = 8
    @Local private var minute = 30
    @Local private var to: [String: Bool] = [:]
    @Local private var saving = false

    var body: some View {
        let open = Binding(get: { steward.stewardPanels.scheduleOpen }, set: { steward.stewardPanels.scheduleOpen = $0 })
        let on = !setup["briefAt"].str.isEmpty
        HStack(spacing: 6) {
            Button { open.wrappedValue = true } label: { Picked(setup["briefLine"].str) }
                .buttonStyle(.option)
                .disabled(!on)
                .help(L.text("什么时候写，还发到哪里"))
                .popover(isPresented: open, width: Popover.width) { form }
            Toggle(L.text("每天写简报"), isOn: Binding(get: { on }, set: { on in
                Task { await steward.setStewardBrief(at: on ? setup["briefDefault"].str : "") }
            }))
        }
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
