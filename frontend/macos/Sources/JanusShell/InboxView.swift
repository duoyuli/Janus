import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// The global inbox: what every run is waiting on the person for. For each item there are three
/// choices: deal with it now (open the run), later (put it off, only when nothing waits on it),
/// or ignore it (stop showing it; the run stays as it is). Runs that are just working are folded
/// away by default, so the window is not a place to watch them work.
// @project-doc docs/architecture/20261206-macos_screens.md#inbox
struct InboxView: View {
    let stores: AppStores
    private var store: AppStore { stores.root }

    var body: some View {
        let inbox = store.inbox
        let pending = inbox.pending
        let later = inbox.later
        let working = store.goalsAtWork
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                PageHeader(title: L.text("收件箱"),
                           subtitle: pending.isEmpty ? L.text("所有团队的待处理") : L.text("所有团队的待处理 · \(pending.count) 件"))
                if pending.isEmpty {
                    EmptyState(title: L.text("清空了，没有待处理的事。"),
                               detail: working.isEmpty ? L.text("也没有在干活的任务。") : L.text("\(working.count) 个任务在干活，需要你拍板时会出现在这里。")) {
                        // Nothing has come here yet: what would, shown on the demonstration.
                        if store.teams.isEmpty { Button(L.text("看一次演示")) { stores.startTour() } }
                    }
                } else {
                    Card(padding: 4) {
                        ForEach(pending) { e in
                            let lead = e == pending.first
                            row(e, lead: lead, now: L.nowMs())
                            quick(e, lead: lead)
                            if e != pending.last { Divider() }
                        }
                    }
                }

                if !later.isEmpty {
                    DisclosureGroup(isExpanded: Binding(get: { inbox.showLater }, set: { inbox.showLater = $0 })) {
                        Card(padding: 4) {
                            ForEach(later) { e in
                                HStack(alignment: .firstTextBaseline) {
                                    summary(e, now: L.nowMs())
                                    Spacer()
                                    Text(L.text("到 \(L.dateTime(e.snoozedUntil ?? 0))")).font(.caption).foregroundStyle(.secondary)
                                    Button(L.text("现在处理")) { Task { await inbox.wake(e.key, store: store) } }
                                }
                                .padding(.horizontal, 10).padding(.vertical, 8)
                                if e != later.last { Divider() }
                            }
                        }
                        .padding(.top, 6)
                    } label: {
                        Text(L.text("已推迟（\(later.count)）")).font(.headline)
                    }
                }

                DisclosureGroup(isExpanded: Binding(get: { inbox.showWorking }, set: { inbox.showWorking = $0 })) {
                    Card(padding: 4) {
                        if working.isEmpty { EmptyNote(L.text("没有在干活的任务")).padding(10) }
                        ForEach(working, id: \.self) { r in
                            let (label, tone) = runLabel(r)
                            Button { store.open(.record(r["id"].str, Owner(r["owner"].str))) } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(r["title"].str).lineLimit(1)
                                        Text(teamName(r)).font(.caption).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    Pill(label, tone)
                                }
                                .padding(.horizontal, 10).padding(.vertical, 8)
                                .contentShape(Rectangle())
                                .hoverable(Radius.control)
                            }
                            .buttonStyle(.plain)
                            if r != working.last { Divider() }
                        }
                    }
                    .padding(.top, 6)
                } label: {
                    Text(L.text("干活中（\(working.count)）")).font(.headline)
                }
                .help(L.text("干活中的任务默认收起，需要你时会冒出来"))
            }
            .padding(24)
            .frame(maxWidth: 820, alignment: .leading)
            .frame(maxWidth: .infinity)
            // An answered or put-off entry slides out instead of the rows below jumping up.
            .animation(Motion.quick, value: pending.map(\.key) + later.map(\.key))
        }
        .navigationTitle(L.text("收件箱"))
    }

    /// One entry: what it is, then its actions. The one way forward is the only worded button; the
    /// quieter choices, later and ignore, are glyphs in fixed places, so every row lines up. Only
    /// the first entry (`lead`) puts its way forward in ink: a screen of ink buttons has no first.
    private func row(_ e: InboxEntry, lead: Bool, now: Double) -> some View {
        let (symbol, tone) = (e.symbol, e.tone)
        return HStack(alignment: .center, spacing: 12) {
            IconTile(symbol: symbol, tint: tone.color, size: 30, neutral: true)
            summary(e, now: now)
            Spacer(minLength: 12)
            HStack(spacing: 2) {
                if e.canWait {
                    later(e)
                } else {
                    // Nothing to put off: the place stays, so the glyphs below and above line up.
                    Color.clear.frame(width: Self.glyph, height: Self.glyph).accessibilityHidden(true)
                }
                IconButton(symbol: "eye.slash", label: L.text("忽略"), size: 13,
                           help: e.canWait ? L.text("忽略：不再提醒；任务保持原样，在任务记录里还能找到") : L.text("忽略：不再提醒；对方会一直等着，在任务页还能处理")) {
                    Task { await store.inbox.ignore(e.key, store: store) }
                }
            }
            // Both buttons take the place of 「去处理」, so the glyphs line up on every row.
            ZStack(alignment: .trailing) {
                Button(L.text("去处理")) {}.buttonStyle(.primary).hidden().accessibilityHidden(true)
                if e.actions.isEmpty {
                    let open = Button(L.text("去处理")) { store.open(.record(e.run, e.owner)) }
                    if lead { open.buttonStyle(.primary) } else { open.buttonStyle(.bordered) }
                } else {
                    // The quick answers below are the way forward; this only opens the run.
                    Button(L.text("详情")) { store.open(.record(e.run, e.owner)) }.help(L.text("打开这个任务，看完整的请求"))
                }
            }
        }
        .padding(.horizontal, 10).padding(.vertical, 12)
        .tourSpot(.inboxEntry, store.tourStage, when: e.run == store.tourStage?.run)
    }

    /// The side of an `IconButton` of size 13, which the later menu and the empty place match.
    private static let glyph: CGFloat = 24

    /// Put it off: a clock that opens the times to come back at.
    private func later(_ e: InboxEntry) -> some View {
        Menu {
            Button(L.text("1 小时后")) { Task { await store.inbox.snooze(e.key, until: Date().addingTimeInterval(3600), store: store) } }
            Button(L.text("4 小时后")) { Task { await store.inbox.snooze(e.key, until: Date().addingTimeInterval(4 * 3600), store: store) } }
            Button(L.text("明天上午 9 点")) { Task { await store.inbox.snooze(e.key, until: Self.tomorrowMorning(), store: store) } }
        } label: {
            Image(systemName: "clock")
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(.secondary)
                .frame(width: Self.glyph, height: Self.glyph)
                .contentShape(Rectangle())
        }
        // A plain menu: the glyph keeps its gray, as the ignore glyph beside it.
        .quietMenu(hover: 5)
        .help(L.text("推迟：先放一放，到点再提醒。没人在等，推迟不会卡住任务"))
        .accessibilityLabel(L.text("推迟"))
    }

    /// A plain choice is answered right here: the agent waiting on it goes on at once. The choice
    /// the server marks `prominent` is in ink on the first entry only, as its 「去处理」 would be.
    @ViewBuilder private func quick(_ e: InboxEntry, lead: Bool) -> some View {
        if !e.actions.isEmpty {
            let busy = store.inbox.answering.contains(e.key)
            HStack(spacing: 8) {
                ForEach(e.actions.indices, id: \.self) { i in
                    let a = e.actions[i]
                    let b = Button(a.label) { Task { await store.inbox.act(e, a, store: store) } }.disabled(busy || a.disabled).help(a.help)
                    if a.prominent && lead { b.buttonStyle(.primary) } else { b.buttonStyle(.bordered) }
                }
                if busy { ProgressView().controlSize(.small) }
            }
            .padding(.leading, 52).padding(.trailing, 10).padding(.bottom, 12)
        }
    }

    private func summary(_ e: InboxEntry, now: Double) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(e.title).font(.body.weight(.medium)).lineLimit(2)
            if !e.text.isEmpty { Text(e.text).font(.callout).foregroundStyle(.secondary).lineLimit(2) }
            Text(verbatim: [e.teamName, e.runTitle, e.sub, e.ts > 0 ? L.ago(e.ts, now) : ""].filter { !$0.isEmpty }.joined(separator: " · "))
                .font(.caption).foregroundStyle(.secondary).lineLimit(1)
        }
    }

    private func teamName(_ r: JSON) -> String {
        store.team(r["snapshot"]["team"]["id"].str)?.name ?? r["workdir"].str
    }

    private static func tomorrowMorning() -> Date {
        let cal = Calendar.current
        let tomorrow = cal.date(byAdding: .day, value: 1, to: Date()) ?? Date()
        return cal.date(bySettingHour: 9, minute: 0, second: 0, of: tomorrow) ?? tomorrow
    }
}
