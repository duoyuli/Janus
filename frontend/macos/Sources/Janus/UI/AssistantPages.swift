import SwiftUI

// The assistant's pages of what it wrote: every brief to look back at, and, on its context page,
// what it keeps about the person (另一个我) and what it did (操作记录). Each is the server's view;
// the page only lays it out.
// @project-doc docs/architecture/20261031-frontend.md#assistant

/// When the daily brief is written, behind a button that says how it stands (the server's words:
/// 「每天 08:30」 or 「每日简报已关闭」): a panel with the brief's switch and time. Saved only by
/// 「保存」; 「取消」 leaves it as it was. The time is in Janus's time zone. How often it organizes
/// in between heads its memory (`AssistantOrganizeRow`).
// @project-doc docs/architecture/20261031-frontend.md#assistant
struct AssistantSchedule: View {
    let store: AppStore
    /// The view's `setup`: `briefAt` (`HH:MM`, or empty for none), `briefDefault` (the time it
    /// takes when switched back on), `briefLine`, what the button says, and `briefTo`, where else
    /// each brief goes (a row per channel, with the settings field that saves it).
    let setup: JSON
    @Local private var on = true
    /// Each `briefTo` row's choice, by its field.
    @Local private var to: [String: Bool] = [:]
    @Local private var hour = 8
    @Local private var minute = 30
    @Local private var saving = false

    var body: some View {
        let open = Binding(get: { store.assistantScheduleOpen }, set: { store.assistantScheduleOpen = $0 })
        Button { open.wrappedValue = true } label: {
            Label(setup["briefLine"].str, systemImage: setup["briefAt"].str.isEmpty ? "bell.slash" : "alarm")
        }
        .help(L.text("每日简报什么时候写"))
        .popover(isPresented: open, arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 12) {
                Text(L.text("每日简报")).font(.headline)
                HStack {
                    Text(L.text("每天写一份"))
                    Spacer()
                    Toggle(L.text("每天写一份"), isOn: $on).toggleStyle(.switch).labelsHidden().controlSize(.small)
                }
                if on {
                    HStack {
                        Text(L.text("时间"))
                        Spacer()
                        ClockPicker(hour: $hour, minute: $minute)
                    }
                }
                Text(L.text("按 Janus 的时区（\(store.timeZone?["using"].string ?? NSTimeZone.default.identifier)）"))
                    .font(.caption).foregroundStyle(.secondary)
                let channels = setup["briefTo"].array
                if !channels.isEmpty {
                    Divider()
                    Text(L.text("简报同时发到")).font(.subheadline.weight(.semibold))
                    ForEach(channels, id: \.["field"].str) { c in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text(c["label"].str)
                                Spacer()
                                Toggle(c["label"].str, isOn: Binding(get: { to[c["field"].str] ?? false }, set: { to[c["field"].str] = $0 }))
                                    .toggleStyle(.switch).labelsHidden().controlSize(.small)
                                    .disabled(!c["enabled"].truthy)
                            }
                            Text(c["note"].str).font(.caption).foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
                HStack {
                    Spacer()
                    Button(L.text("取消")) { open.wrappedValue = false }.keyboardShortcut(.cancelAction)
                    Button(L.text("保存")) { save() }.buttonStyle(.primary).keyboardShortcut(.defaultAction).disabled(saving)
                }
            }
            .popoverBody()
            .onAppear(perform: reset)
        }
    }

    /// The panel starts from what is saved: the brief off, or on at the saved time (the default
    /// when off).
    private func reset() {
        let at = setup["briefAt"].str
        on = !at.isEmpty
        to = Dictionary(uniqueKeysWithValues: setup["briefTo"].array.map { ($0["field"].str, $0["on"].truthy) })
        let parts = (at.isEmpty ? setup["briefDefault"].str : at).split(separator: ":").compactMap { Int($0) }
        guard parts.count == 2 else { return }
        (hour, minute) = (parts[0], parts[1])
    }

    private func save() {
        let at = on ? String(format: "%02d:%02d", hour, minute) : ""
        saving = true
        Task {
            if await store.setAssistantBrief(at: at, to: to) { store.assistantScheduleOpen = false }
            saving = false
        }
    }
}

/// The briefs, kept until the person deletes them: the days on the left, the one picked on the
/// right with what it read, what it did, and what happened after it, for looking back.
struct AssistantBriefs: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let briefs = view["briefs"].array
        let b = view["brief"]
        PageHeader(title: L.text("简报"), subtitle: L.text("按日期留着，不要的可以删掉")) {
            AssistantSchedule(store: store, setup: view["setup"])
            Button(L.text("现在写一份")) { Task { await store.showAssistantBrief(nil); await store.assistantBrief() } }
                .disabled(view["working"].string != nil || view["sources"].array.isEmpty)
                .help(L.text("先收一遍新内容，再写一份新的简报"))
        }
        if let w = view["working"].string {
            HStack(spacing: 8) { ProgressView().controlSize(.small); Text(w).font(.callout).foregroundStyle(.secondary) }
        }
        if briefs.isEmpty {
            EmptyNote(view["noBrief"].str)
        } else {
            HStack(alignment: .top, spacing: 16) {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(briefs, id: \.["id"].str) { day in
                        let picked = day["id"] == b["id"]
                        Button { Task { await store.showAssistantBrief(day["id"].str) } } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                HStack {
                                    Text(day["day"].str).font(.callout.weight(.semibold))
                                    Spacer()
                                    Text(day["weekday"].str).font(.caption).foregroundStyle(.secondary)
                                }
                                Text(day["first"].str).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                            }
                            .padding(.horizontal, 10).padding(.vertical, 7)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(picked ? Color.card : .clear, in: RoundedRectangle(cornerRadius: 8))
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .contextMenu {
                            Button(L.text("删除这份简报…"), role: .destructive) { drop(day["id"].str, title: day["day"].str) }
                        }
                    }
                }
                .frame(width: 220)
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(b["title"].str).font(.display(.title2))
                        Text(b["meta"].str).font(.caption).foregroundStyle(.secondary)
                        if let sent = b["sent"]["text"].string {
                            Label(sent, systemImage: b["sent"]["ok"].truthy ? "checkmark.circle" : "clock")
                                .font(.caption).foregroundStyle(b["sent"]["ok"].truthy ? Tone.green.color : .secondary)
                        }
                    }
                    MarkdownText(text: b["text"].str)
                    if let r = b["result"].string {
                        Text(r).font(.callout).foregroundStyle(.secondary)
                    }
                    SectionTitle(title: L.text("那天之后"))
                    let after = b["after"].array
                    if after.isEmpty {
                        Text(L.text("之后还没有别的动静。")).font(.callout).foregroundStyle(.secondary)
                    }
                    ForEach(after.map(\.str), id: \.self) { line in
                        Text(line).font(.callout).fixedSize(horizontal: false, vertical: true)
                    }
                    HStack {
                        Button(L.text("就这份问它…")) {
                            store.assistantDraft = L.text("关于\(b["title"].str)：")
                            store.assistantPage = .home
                        }
                        .help(L.text("回到对话，带上这份简报接着问"))
                        Spacer()
                        Button(L.text("删除"), role: .destructive) { drop(b["id"].str, title: b["title"].str) }
                            .help(L.text("删掉这份简报；「操作记录」里仍记着写过它"))
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    private func drop(_ id: String, title: String) {
        guard confirm(L.text("删除「\(title)」？"), L.text("删了就找不回来；今天的删了，今天也不会再写一份。"), ok: L.text("删除")) else { return }
        Task { await store.dropAssistantBrief(id) }
    }
}

/// 另一个我: what the assistant keeps about the person, by topic; each entry with where it came
/// from, whether it is new or changed today (and what it was), to rewrite or delete; and a way to
/// write one of their own.
struct AssistantMemory: View {
    let store: AppStore
    let view: JSON
    @Local private var editing: String?
    @Local private var text = ""
    @Local private var adding = false
    @Local private var topic = ""

    var body: some View {
        let page = view["memory"]
        let topics = page["topics"].array
        AssistantContextLead(text: L.text("助理从你的对话、通知和会话里自己记的，不用审批，你随时能改、能删")) {
            Button(L.text("自己写一条")) { adding = true; text = ""; topic = "" }
        }
        Card { AssistantOrganizeRow(store: store, setup: view["setup"]) }
        Text(page["line"].str).font(.callout).foregroundStyle(.secondary)
        if adding {
            Card {
                HStack {
                    TextField(L.text("主题，比如 工作"), text: $topic).textFieldStyle(.roundedBorder).frame(width: 140)
                    TextField(L.text("内容"), text: $text, axis: .vertical).textFieldStyle(.roundedBorder)
                    Button(L.text("保存")) {
                        Task { if await store.addAssistantMemory(topic: topic, text: text) { adding = false } }
                    }
                    .buttonStyle(.primary).disabled(text.trimmingCharacters(in: .whitespaces).isEmpty)
                    Button(L.text("取消")) { adding = false }
                }
            }
        }
        if topics.isEmpty && !adding {
            EmptyNote(L.text("还没有。助理读了信息源后，会把你的身份、工作、偏好这类长期的事记在这里；你在对话里说的也会记进来。"))
        }
        ForEach(topics, id: \.["topic"].str) { t in
            SectionTitle(title: t["topic"].str)
            VStack(spacing: 6) {
                ForEach(t["entries"].array, id: \.["id"].str) { m in entry(m) }
            }
        }
    }

    private func entry(_ m: JSON) -> some View {
        let id = m["id"].str
        return Card(padding: 0, spacing: 0) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if editing == id {
                    TextField(L.text("内容"), text: $text, axis: .vertical).textFieldStyle(.roundedBorder).onSubmit { save(id) }
                    Button(L.text("保存")) { save(id) }.buttonStyle(.primary)
                    Button(L.text("取消")) { editing = nil }
                } else {
                    if let tag = m["tag"].string { Pill(tag, .blue) }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(m["text"].str).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                        if let was = m["was"].string { Text(was).font(.caption).foregroundStyle(.secondary) }
                    }
                    Spacer(minLength: 8)
                    Text(verbatim: "\(m["from"].str) · \(m["at"].str)").font(.caption).foregroundStyle(.secondary)
                    Button(L.text("改")) { text = m["text"].str; editing = id }.buttonStyle(.link).font(.caption)
                    Button(L.text("删…")) { drop(id, text: m["text"].str) }.buttonStyle(.link).font(.caption)
                }
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
        }
    }

    private func save(_ id: String) {
        Task { if await store.editAssistantMemory(id, text: text) { editing = nil } }
    }

    private func drop(_ id: String, text: String) {
        guard confirm(L.text("删除这条记忆？"), L.text("「\(L.short(text, 60))」会从「另一个我」里删掉，助理之后不再用它。"), ok: L.text("删除")) else { return }
        Task { await store.dropAssistantMemory(id) }
    }
}

/// 操作记录: what the assistant did, by day, newest first, with its briefs: each row with what can be done
/// about it — undo it, see the brief, open the proposal while it waits.
struct AssistantLog: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let days = view["log"].array
        AssistantContextLead(text: L.text("助理每一次写记忆、记待办、提方案、整理文件夹、写简报都记在这里；能撤销的在这里撤销")) { EmptyView() }
        if days.isEmpty {
            EmptyNote(L.text("还没有操作记录。助理做的每件事都记在这里。"))
        }
        ForEach(days, id: \.["day"].str) { d in
            Text(d["day"].str).font(.caption).foregroundStyle(.secondary).padding(.top, 6)
            VStack(spacing: 0) {
                ForEach(d["rows"].array, id: \.["id"].str) { r in
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        Text(r["at"].str).font(.callout.monospacedDigit()).foregroundStyle(.secondary).frame(width: 44, alignment: .leading)
                        Text(r["kind"].str).font(.caption).foregroundStyle(.secondary).frame(width: 72, alignment: .leading)
                        Text(r["line"].str).strikethrough(r["undone"].truthy).foregroundStyle(r["undone"].truthy ? .secondary : .primary)
                            .fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 8)
                        action(r)
                    }
                    .padding(.vertical, 7)
                    Divider()
                }
            }
        }
    }

    @ViewBuilder private func action(_ r: JSON) -> some View {
        let target = r["target"].str
        if r["undone"].truthy {
            Text(L.text("已撤销")).font(.caption).foregroundStyle(.secondary)
        } else {
            switch r["action"].str {
            case "undo": Button(L.text("撤销")) { Task { await store.undoAssistant(target) } }.buttonStyle(.link).font(.callout)
            case "brief":
                Button(L.text("看")) { Task { await store.showAssistantBrief(target); store.assistantPage = .briefs } }.buttonStyle(.link).font(.callout)
            case "proposal":
                Button(L.text("看看")) { store.assistantPage = .home; store.assistantProposal = target }.buttonStyle(.link).font(.callout)
            default: EmptyView()
            }
        }
    }
}
