import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The inbox: everything, in any project, that waits on the person, each under what it belongs to
/// with its answers right there. One can be put off (when nothing is held up by it) or no longer
/// shown. What is only working is listed last.
// @project-doc docs/architecture/20261206-macos_screens.md#inbox
struct InboxView: View {
    let stores: AppStores
    private var store: AppStore { stores.root }

    var body: some View {
        let inbox = store.inbox
        let pending = inbox.pending
        VStack(spacing: 6) {
            Bar { Text(L.text("收件箱")).font(.strong) }
            ScrollPage(width: 760) {
                Text(pending.isEmpty ? L.text("没有事等你") : L.text("\(pending.count) 件事等你")).font(.display)
                if pending.isEmpty {
                    Text(L.text("要你批准、回答的，和刚交付的，都会出现在这里。")).foregroundStyle(Color.dim).padding(.top, 8)
                }
                // Lazy: a long list lays out what is on screen.
                LazyVStack(alignment: .leading, spacing: 26) {
                    ForEach(pending) { e in
                        EntryView(store: store, entry: e, first: e == pending.first)
                            .tourSpot(.inboxEntry, store.tourStage, when: e.run == store.tourStage?.run)
                    }
                }
                .padding(.top, 24)
                if !inbox.later.isEmpty { later(inbox.later).padding(.top, 32) }
                if !store.working.isEmpty { working.padding(.top, 32) }
            }
        }
        // An answered or put-off entry slides out instead of the rows below jumping up.
        .animation(Motion.quick, value: pending.map(\.key) + inbox.later.map(\.key))
    }

    private func later(_ entries: [InboxEntry]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            BlockTitle(L.text("已推迟")).padding(.bottom, 6)
            ForEach(entries) { e in
                Line {
                    TwoLines(e.runTitle, [e.projectName, L.text("到 \(L.dateTime(e.snoozedUntil ?? 0)) 再提醒")].filter { !$0.isEmpty }.joined(separator: L.text("，")))
                } trail: {
                    Button(L.text("现在处理")) { Task { await store.inbox.wake(e.key, store: store) } }.buttonStyle(.line).controlSize(.small)
                }
            }
        }
    }

    private var working: some View {
        VStack(alignment: .leading, spacing: 0) {
            BlockTitle(L.text("干活中")).padding(.bottom, 6)
            ForEach(store.working) { RecordLine(store: store, record: $0, project: true) }
            Text(L.text("需要你时会出现在上面。")).font(.note).foregroundStyle(Color.faint).padding(.top, 8)
        }
    }
}

/// One entry: what it belongs to and the two ways to put it aside, then what is asked.
private struct EntryView: View {
    let store: AppStore
    let entry: InboxEntry
    /// Only the first entry has its answer in ink: a page of ink buttons has no first.
    let first: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Button(action: open) {
                    HStack(spacing: 8) {
                        if !entry.projectName.isEmpty { Text(entry.projectName).foregroundStyle(Color.faint).layoutPriority(1) }
                        Text(entry.runTitle).font(.strong)
                        Spacer(minLength: 0)
                    }
                    .lineLimit(1).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                if entry.canWait {
                    OptionMenu(L.text("推迟"), help: L.text("先放一放，到点再提醒。没人在等，推迟不会卡住任务")) {
                        Button(L.text("1 小时后")) { snooze(Date().addingTimeInterval(3600)) }
                        Button(L.text("4 小时后")) { snooze(Date().addingTimeInterval(4 * 3600)) }
                        Button(L.text("明天上午 9 点")) { snooze(Self.tomorrowMorning()) }
                    }
                }
                Button(L.text("忽略")) { Task { await store.inbox.ignore(entry.key, store: store) } }
                    .buttonStyle(.option)
                    .help(entry.canWait ? L.text("不再提醒，它保持原样，在它的页面里还能找到") : L.text("不再提醒；对方会一直等着，在它的页面里还能处理"))
            }
            if entry.actions.isEmpty { row } else { ask }
        }
    }

    /// Nothing to answer from here: what it is, and the way to it.
    private var row: some View {
        Line {
            Faces(store.inbox.people(run: entry.run), size: 20, most: 3)
        } content: {
            TwoLines(entry.title, detail)
        } trail: {
            Text(entry.ts > 0 ? L.ago(entry.ts, L.nowMs()) : "").font(.note).foregroundStyle(Color.faint)
            Button(L.text("去看看"), action: open).buttonStyle(.line).controlSize(.small)
        }
        .overlay(alignment: .bottom) { Color.line.frame(height: 1) }
    }

    /// A question or an approval, answered right here: the one waiting on it goes on at once.
    private var ask: some View {
        let busy = store.inbox.answering.contains(entry.key)
        let command = entry.kind == .approval && !entry.text.isEmpty
        return VStack(alignment: .leading, spacing: 10) {
            Text(entry.title).font(command ? .text : .strong).fixedSize(horizontal: false, vertical: true)
            if command {
                Text(entry.text).font(.mono).lineLimit(6).selectable()
                    .padding(.horizontal, 12).padding(.vertical, 9).frame(maxWidth: .infinity, alignment: .leading)
                    .background(Color.pane, in: RoundedRectangle(cornerRadius: Radius.field))
                if !entry.sub.isEmpty { Text(entry.sub).font(.note).foregroundStyle(Color.dim) }
            } else if !detail.isEmpty {
                Text(detail).foregroundStyle(Color.dim).lineLimit(6).fixedSize(horizontal: false, vertical: true)
            }
            FlowLayout(spacing: 8) {
                ForEach(entry.actions.indices, id: \.self) { i in
                    let a = entry.actions[i]
                    let button = Button(a.label) { Task { await store.inbox.act(entry, a, store: store) } }.disabled(busy || a.disabled).help(a.help)
                    if a.prominent && first { button.buttonStyle(.primary) } else { button }
                }
                Button(L.text("去看看"), action: open)
                if busy { ProgressView().controlSize(.small) }
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.youGround, in: RoundedRectangle(cornerRadius: Radius.pane))
    }

    private var detail: String { [entry.text, entry.sub].filter { !$0.isEmpty }.joined(separator: "\n") }

    private func open() { store.open(.record(entry.run, entry.owner)) }
    private func snooze(_ until: Date) { Task { await store.inbox.snooze(entry.key, until: until, store: store) } }

    private static func tomorrowMorning() -> Date {
        let cal = Calendar.current
        let tomorrow = cal.date(byAdding: .day, value: 1, to: Date()) ?? Date()
        return cal.date(bySettingHour: 9, minute: 0, second: 0, of: tomorrow) ?? tomorrow
    }
}
