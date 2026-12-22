import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// The audit log in the panel: every state on the page comes from these events. One opened shows
/// what it holds; 「回放到这里」 puts the page beside it back to that moment.
// @project-doc docs/architecture/20261206-macos_run_page.md#replay
struct AuditPane: View {
    let run: RecordModel

    var body: some View {
        // The whole log, read when it opens (`RecordModel.loadLog`).
        let events = run.log ?? []
        let rows = matching(events)
        // The newest `auditShown`, and the one replayed or selected wherever it is.
        let from = min(max(0, rows.count - run.auditShown), run.highlight.flatMap { h in rows.firstIndex { $0.seq == h } } ?? rows.count)
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 4) {
                rules
                HStack(spacing: 0) {
                    filters(events)
                    Spacer(minLength: 8)
                    Text(verbatim: L.text("\(rows.count) 条")).font(.note).foregroundStyle(Color.faint)
                }
                .padding(.leading, -8)
            }
            .padding(.horizontal, 16).padding(.top, 12).padding(.bottom, 6)
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        if run.log == nil {
                            HStack(spacing: 8) {
                                ProgressView().controlSize(.small)
                                Text(L.text("正在读取事件…")).font(.note).foregroundStyle(Color.dim)
                            }
                            .padding(.vertical, 8)
                        }
                        if from > 0 {
                            Button(L.text("显示更早的 \(min(RecordModel.auditBatch, from)) 条（还有 \(from) 条）")) { run.auditShown += RecordModel.auditBatch }
                                .buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim).padding(.vertical, 8)
                        }
                        ForEach(rows[from...]) { AuditRow(run: run, e: $0).id($0.seq) }
                    }
                    .padding(.horizontal, 16).padding(.bottom, 20)
                }
                .defaultScrollAnchor(run.highlight == nil ? .bottom : nil, for: .initialOffset)
                .onChange(of: run.log != nil, initial: true) { _, read in
                    // Once its row is laid out.
                    if read, let h = run.highlight { DispatchQueue.main.async { proxy.scrollTo(h, anchor: .center) } }
                }
                .onChange(of: run.highlight) { _, h in if let h, rows.contains(where: { $0.seq == h }) { proxy.scrollTo(h) } }
            }
        }
        .task { run.loadLog() }
    }

    private func matching(_ events: [Event]) -> [Event] {
        // Which filter each kind shows under is the server's (`auditCategories` of `GET /api/meta`).
        let categories = run.store.meta["auditCategories"]
        return events.filter { e in
            (run.auditCat == "all" || (categories[e.type.rawValue].string ?? "subtasks") == run.auditCat)
                && (run.auditSubtask.isEmpty || e.subtask == run.auditSubtask || e.data["target"].str == run.auditSubtask)
                && (run.auditActor.isEmpty || e.actor == run.auditActor || e.to == run.auditActor)
        }
    }

    /// One line when every rule holds; the list opens on its own when one does not.
    private var rules: some View {
        let line = run.state.auditLine
        let open = !line.ok || run.invariantsOpen
        return VStack(alignment: .leading, spacing: 6) {
            FoldLine(open: open) { run.invariantsOpen.toggle() } label: {
                Text(verbatim: line.text).foregroundStyle(line.ok ? Color.dim : .you)
                Text(verbatim: line.note).lineLimit(1)
            }
            if open {
                ForEach(run.state.audit, id: \.0) { rule in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Image(systemName: rule.1 ? "checkmark" : "xmark").font(.system(size: 10, weight: .semibold)).foregroundStyle(rule.1 ? Color.faint : .you).frame(width: 14)
                            .accessibilityLabel(rule.1 ? L.text("满足") : L.text("不满足"))
                        Text(rule.0).foregroundStyle(Color.dim)
                        Text(rule.2).foregroundStyle(Color.faint)
                    }
                    .font(.note).padding(.leading, 17)
                }
            }
        }
    }

    @ViewBuilder private func filters(_ events: [Event]) -> some View {
        let st = run.state
        menu(L.categoryLabel, get: run.auditCat, help: L.text("事件类别")) { run.auditCat = $0 }
        menu([("", L.text("全部子任务"))] + st.order.map { ($0, "\($0) \(L.short(st.subtasks[$0]?.title ?? "", 14))") }, get: run.auditSubtask, help: L.text("子任务")) { run.auditSubtask = $0 }
        menu([("", L.text("全部参与者"))] + actors(events).map { ($0, run.who($0).name) }, get: run.auditActor, help: L.text("参与者")) { run.auditActor = $0 }
    }

    private func actors(_ events: [Event]) -> [String] {
        var seen = Set<String>()
        return events.flatMap { [$0.actor, $0.to].compactMap { $0 } }.filter { !$0.isEmpty && seen.insert($0).inserted }
    }

    private func menu(_ items: [(String, String)], get: String, help: String, set: @escaping (String) -> Void) -> some View {
        OptionMenu(items.first { $0.0 == get }?.1 ?? get, help: help) {
            ForEach(items, id: \.0) { item in
                Button { set(item.0) } label: { if item.0 == get { Label(item.1, systemImage: "checkmark") } else { Text(item.1) } }
            }
        }
    }
}

/// One event: when, who and what in a line; once opened, the checks it carries, all of it as
/// recorded, and the way back to that moment.
private struct AuditRow: View {
    let run: RecordModel
    let e: Event

    var body: some View {
        let open = run.highlight == e.seq
        VStack(alignment: .leading, spacing: 8) {
            Button { run.highlight = open ? nil : e.seq } label: {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(verbatim: "\(e.seq)").font(.mono(11.5)).foregroundStyle(Color.faint).frame(width: 34, alignment: .trailing)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(e.text.isEmpty ? e.raw["type"].str : e.text).lineLimit(open ? 6 : 1).multilineTextAlignment(.leading)
                        HStack(spacing: 8) {
                            Text(L.clock(e.ts)).font(.mono(11.5))
                            Text(verbatim: run.who(e.actor).name + (e.to.map { " → \(run.who($0).name)" } ?? ""))
                            if let t = e.subtask { Text(verbatim: t + (e.attempt.map { " #\($0)" } ?? "")).font(.mono(11.5)) }
                            Text(e.raw["type"].str).font(.mono(11.5)).truncationMode(.tail)
                        }
                        .font(.fine).foregroundStyle(Color.faint).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
            if open {
                VStack(alignment: .leading, spacing: 8) {
                    // A result shows each criterion with its evidence, so the log does not have to be
                    // read as raw JSON.
                    CheckLines(lines: run.state.checks[e.seq] ?? [])
                    CodeBlock(text: e.raw.pretty(), maxHeight: nil)
                    Button(L.text("回放到这里")) { run.replay = e.seq }.controlSize(.small)
                        .help(L.text("看第 \(e.seq) 条事件时的样子"))
                }
                .padding(.leading, 44)
            }
        }
        .padding(.vertical, 7)
        .overlay(alignment: .top) { Color.line.frame(height: 1) }
        .background(run.replay == e.seq ? Color.up2 : .clear)
    }
}
