import SwiftUI

// The assistant's pages of what it wrote: every brief to look back at, what it keeps about the
// person (关于我), and what it did. Each is the server's view; the page only lays it out.
// @project-doc docs/architecture/20261031-frontend.md#assistant

/// Whether a brief is written every day, and at what time: a switch, and while it is on the
/// system's time picker beside it, in Janus's time zone. A change is saved once the person stops
/// changing it.
struct AssistantBriefTime: View {
    let store: AppStore
    /// `HH:MM`, or empty for none.
    let at: String
    /// The time it takes when switched back on (the server's default).
    let fallback: String
    @Local private var time = Date()
    @Local private var saving: Task<Void, Never>?

    var body: some View {
        HStack(spacing: 8) {
            Toggle(L.text("每日简报"), isOn: Binding(get: { !at.isEmpty }, set: { on in save(on ? fallback : "") }))
                .toggleStyle(.switch).controlSize(.small)
            if !at.isEmpty {
                DatePicker(L.text("每天几点写简报"), selection: $time, displayedComponents: .hourAndMinute)
                    .labelsHidden().datePickerStyle(.stepperField)
                    .onChange(of: time) {
                        let hm = Calendar.current.dateComponents([.hour, .minute], from: time)
                        let text = String(format: "%02d:%02d", hm.hour ?? 0, hm.minute ?? 0)
                        if text != at { save(text, after: 0.8) }
                    }
            }
        }
        .help(L.text("每天按 Janus 的时区在这个时间写一份简报；关掉就不写"))
        .onAppear(perform: reset)
        .onChange(of: at) { reset() }
    }

    /// The picker shows the saved time, today.
    private func reset() {
        let parts = at.split(separator: ":").compactMap { Int($0) }
        guard parts.count == 2 else { return }
        time = Calendar.current.date(bySettingHour: parts[0], minute: parts[1], second: 0, of: Date()) ?? time
    }

    private func save(_ value: String, after seconds: Double = 0) {
        saving?.cancel()
        saving = Task {
            if seconds > 0 { try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000)) }
            if !Task.isCancelled { await store.setAssistantBriefTime(value) }
        }
    }
}

/// The briefs, every one kept: the days on the left, the one picked on the right with what it
/// read, what it did, and what happened after it, for looking back.
struct AssistantBriefs: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let briefs = view["briefs"].array
        let b = view["brief"]
        PageHeader(title: L.text("简报"), subtitle: L.text("每一份都留着")) {
            AssistantBriefTime(store: store, at: view["setup"]["briefAt"].str, fallback: view["setup"]["briefDefault"].str)
            Button(L.text("现在写一份")) { Task { await store.showAssistantBrief(nil); await store.assistantBrief() } }
                .disabled(view["working"].string != nil || view["sources"].array.isEmpty)
                .help(L.text("先收一遍新内容，再写一份新的简报"))
        }
        if let w = view["working"].string {
            HStack(spacing: 8) { ProgressView().controlSize(.small); Text(w).font(.callout).foregroundStyle(.secondary) }
        }
        if briefs.isEmpty {
            Card { Text(view["noBrief"].str).foregroundStyle(.secondary) }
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
                    }
                }
                .frame(width: 220)
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(b["title"].str).font(.display(.title2))
                        Text(b["meta"].str).font(.caption).foregroundStyle(.secondary)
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
                    Button(L.text("就这份问它…")) {
                        store.assistantDraft = L.text("关于\(b["title"].str)：")
                        store.assistantPage = .home
                    }
                    .help(L.text("回到对话，带上这份简报接着问"))
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }
}

/// 关于我: what the assistant keeps about the person, by topic; each entry with where it came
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
        PageHeader(title: L.text("关于我"), subtitle: L.text("助理从你的对话、通知和会话里自己记的，不用审批，你随时能改、能删")) {
            Button(L.text("自己写一条")) { adding = true; text = ""; topic = "" }
        }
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
            Card { Text(L.text("还没有。助理读了信息源后，会把你的身份、工作、偏好这类长期的事记在这里；你在对话里说的也会记进来。")).foregroundStyle(.secondary) }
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
        return HStack(alignment: .firstTextBaseline, spacing: 8) {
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
                Button(L.text("删")) { Task { await store.dropAssistantMemory(id) } }.buttonStyle(.link).font(.caption)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 8)
        .background(Color.card, in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Color.line))
    }

    private func save(_ id: String) {
        Task { if await store.editAssistantMemory(id, text: text) { editing = nil } }
    }
}

/// What the assistant did, by day, newest first, with its briefs: each row with what can be done
/// about it — undo it, see the brief, open the proposal while it waits.
struct AssistantLog: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let days = view["log"].array
        PageHeader(title: L.text("它做过的事"), subtitle: L.text("助理每一次写记忆、记待办、提方案、整理文件夹、写简报都记在这里；能撤销的在这里撤销"))
        if days.isEmpty {
            Card { Text(L.text("还没有记录。助理做的每件事都记在这里。")).foregroundStyle(.secondary) }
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
