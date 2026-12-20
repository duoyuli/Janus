import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// The steward's pages of what it wrote: every brief to look back at, and, on its backstage page,
// what it did (操作记录); the wiki it keeps is in `StewardWiki`. Each is the server's view;
// the page only lays it out.

/// When the daily brief is written, behind a button that says how it stands (the server's words:
/// 「每天 08:30」 or 「每日简报已关闭」): a panel with the brief's switch and time. Saved only by
/// 「保存」; 「取消」 leaves it as it was. The time is in Janus's time zone. How often it organizes
/// in between is chosen on the wiki.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_briefs
struct StewardSchedule: View {
    let store: AppStore
    let steward: StewardStore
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
        let open = Binding(get: { steward.stewardPanels.scheduleOpen }, set: { steward.stewardPanels.scheduleOpen = $0 })
        Button { open.wrappedValue = true } label: {
            Label(setup["briefLine"].str, systemImage: setup["briefAt"].str.isEmpty ? "bell.slash" : "alarm")
        }
        .help(L.text("每日简报什么时候写"))
        .popover(isPresented: open, width: Popover.width) {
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
        $saving.run {
            if await steward.setStewardBrief(at: at, to: to) { steward.stewardPanels.scheduleOpen = false }
        }
    }
}

/// The briefs, kept until the person deletes them: the days on the left, the one picked on the
/// right with what it read, what it did, and what happened after it, for looking back. Under the
/// latest, what Janus lists for the person to act on (`StewardBriefBlocks`).
struct StewardBriefs: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON

    var body: some View {
        let briefs = view["briefs"].array
        let b = view["brief"]
        PageHeader(title: L.text("简报"), subtitle: L.text("按日期留着，不要的可以删掉")) {
            StewardSchedule(store: store, steward: steward, setup: view["setup"])
            Button(L.text("现在写一份")) { Task { await steward.showStewardBrief(nil); await steward.stewardBrief() } }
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
                        Button { Task { await steward.showStewardBrief(day["id"].str) } } label: {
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
                            .background(picked ? Color.card : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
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
                    StewardBriefBlocks(store: store, steward: steward, brief: b, followUps: view["followUps"])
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
                            steward.stewardDraft = L.text("关于\(b["title"].str)：")
                            store.stewardPage = .conversation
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
        Task { await steward.dropStewardBrief(id) }
    }
}

/// Under a brief, the blocks Janus lists, each only when it has something: the follow-ups that can
/// go to a team (on the latest brief), the suggestions on what the person wrote (on the latest),
/// and the wiki's changes in the brief's window, each opening its page.
struct StewardBriefBlocks: View {
    let store: AppStore
    let steward: StewardStore
    let brief: JSON
    /// The follow-ups page's view: where a follow-up can go (`sendTo`, `chat`).
    let followUps: JSON

    var body: some View {
        let send = brief["send"].array
        let review = brief["review"].array
        let changes = brief["changes"].array
        if !send.isEmpty {
            block(L.text("可以派出去的"), count: send.count) {
                ForEach(send, id: \.["id"].str) { f in StewardFollowUpRow(store: store, steward: steward, row: f, followUps: followUps) }
            }
        }
        if !review.isEmpty {
            block(L.text("要你看一眼的"), count: review.count) {
                ForEach(review, id: \.["id"].str) { s in StewardSuggestionRow(steward: steward, suggestion: s) }
            }
        }
        if !changes.isEmpty {
            block(L.text("Wiki 的变化"), count: changes.count) {
                ForEach(changes, id: \.["commit"].str) { c in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(verbatim: "\(c["who"].str) · \(c["line"].str)").fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 8)
                        Text(c["at"].str).font(.caption).foregroundStyle(.secondary)
                        if let page = c["page"].string {
                            Button(L.text("看")) { Task { await steward.openWikiPage(page) } }.buttonStyle(.link)
                                .help(L.text("打开 Wiki 里的这一页"))
                        }
                    }
                }
            }
        }
    }

    private func block<Rows: View>(_ title: String, count: Int, @ViewBuilder rows: () -> Rows) -> some View {
        Card(padding: 12, spacing: 8) {
            HStack(spacing: 6) {
                Text(title).font(.headline)
                Text(verbatim: "\(count)").font(.callout.monospacedDigit()).foregroundStyle(.secondary)
            }
            rows()
        }
        .font(.callout)
    }
}

/// 操作记录: what the steward did, by day, newest first, with its briefs: each row with what can be done
/// about it — undo it, see the brief.
struct StewardActivity: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON

    var body: some View {
        let days = view["activity"].array
        StewardBackstageLead(text: L.text("管家每一次改 Wiki、记跟进、写简报、派活都记在这里；能撤销的在这里撤销")) { EmptyView() }
        if days.isEmpty {
            EmptyNote(L.text("还没有操作记录。管家做的每件事都记在这里。"))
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
                            .help(r["detail"].str)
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
            switch ActivityAction(rawValue: r["action"].str) {
            case .undo: Button(L.text("撤销")) { Task { await steward.undoSteward(target) } }.buttonStyle(.link).font(.callout)
            case .brief:
                Button(L.text("看")) { Task { await steward.showStewardBrief(target); store.stewardPage = .briefs } }.buttonStyle(.link).font(.callout)
            case nil: EmptyView()
            }
        }
    }
}
