import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// An agent that the agent handed work to by itself: a line where it was handed the work, and, opened, all it did.

/// One subagent in one line: what it works on and what it is at right now, how long, how it ended; a click from all
/// it did, where its agent lets that be read.
package struct SubagentRow: View {
    let run: RecordModel
    let line: ServedSubagent
    @Local private var openId = UUID()

    /// What it does now: as its newest frame has it, else as the view does.
    package static func doing(_ run: RecordModel, _ s: ServedSubagent) -> String {
        guard s.running else { return "" }
        let live = run.preview[s.preview]?.subagents[s.id]?.doing ?? ""
        return live.isEmpty ? s.doing : live
    }

    /// 「子 Agent 查排序 · 正在读 a.py」, as the running turn's line says it.
    static func words(_ run: RecordModel, _ s: ServedSubagent) -> String {
        ["\(s.label) \(s.name)", doing(run, s)].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    package var body: some View {
        if line.opens {
            let open = { run.openSubagent(line) }
            Button(action: open) { row }
                .buttonStyle(.plain)
                .accessibilityLabel(L.text("打开「\(line.name)」"))
                .accessibilityValue(said)
                .probedButton(L.text("打开「\(line.name)」"), id: openId, action: open)
        } else {
            row.accessibilityElement(children: .combine)
        }
    }

    private var said: String {
        [Self.doing(run, line), line.badge?.text ?? "", line.took, line.said].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private var row: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(verbatim: line.label).fontWeight(.medium).foregroundStyle(Color.dim).fixedSize()
            Group {
                let doing = Self.doing(run, line)
                if line.running {
                    Shimmer(text: [line.name, doing].filter { !$0.isEmpty }.joined(separator: " · "))
                } else {
                    Text(verbatim: [line.name, line.said].filter { !$0.isEmpty }.joined(separator: " · ")).foregroundStyle(Color.dim).truncationMode(.tail)
                }
            }
            .help([line.name, line.said].filter { !$0.isEmpty }.joined(separator: "\n"))
            if let badge = line.badge {
                let you = badge.tone == .red || badge.tone.needsPerson
                Text(verbatim: badge.text).foregroundStyle(you ? Color.you : Color.faint).fixedSize()
            }
            Spacer(minLength: 4)
            time.monospacedDigit().foregroundStyle(Color.faint).fixedSize()
            if line.opens { Text(L.text("打开")).foregroundStyle(Color.dim).underline().fixedSize() }
        }
        .font(.note).lineLimit(1)
        .padding(.leading, 17).padding(.vertical, 2)
        .contentShape(Rectangle())
    }

    @ViewBuilder private var time: some View {
        if line.running || line.state == .asking, line.start > 0 {
            TimelineView(.periodic(from: .now, by: 1)) { ctx in Text(verbatim: L.dur(max(0, ctx.date.timeIntervalSince1970 * 1000 - line.start))) }
        } else if !line.took.isEmpty {
            Text(verbatim: line.took)
        }
    }
}

/// All a subagent did, as any conversation reads, with nothing to say to it.
struct SubagentPane: View {
    let host: RecordModel

    var body: some View {
        if let run = host.subagent {
            if let err = run.loadError, !run.loaded {
                ProblemPage(problem: err, store: run.store) { await run.read() }
            } else if !run.loaded {
                ProgressView(L.text("正在读取…")).frame(maxHeight: .infinity)
            } else {
                let st = run.shown
                SessionCard(run: run, st: st, title: run.who("lead").name, info: st.session(.member("lead")), target: .member("lead"), place: .reading)
                    .id(run.within?.id)
            }
        }
    }
}

extension RecordModel {
    /// The tabs of the subagent shown and of those it was opened from.
    var subagentTabs: [PanelTab] { zip(subagents, subagentTitles).map { PanelTab(.subagent($0.id), $1) } }
    /// What those tabs are called.
    package var subagentTitles: [String] { subagents.map { $0.name.isEmpty ? subagent?.who("lead").name ?? "" : $0.name } }
}

extension View {
    /// Beside a conversation whose page has no panel of its own: what one of its subagents did.
    package func subagentBeside(_ run: RecordModel) -> some View { modifier(SubagentBeside(run: run)) }
}

private struct SubagentBeside: ViewModifier {
    let run: RecordModel

    func body(content: Content) -> some View {
        GeometryReader { geo in
            PanelBeside(width: geo.size.width, open: run.subagent != nil, full: run.panelFull) { content } panel: {
                if case .subagent? = run.panel {
                    SidePanel(tabs: run.subagentTabs, open: run.panel, full: Bindable(run).panelFull, pick: { run.panel = $0 }, close: { run.panel = nil }) {
                        SubagentPane(host: run)
                    }
                    .pane()
                }
            }
        }
        .onEsc(perform: leaves)
    }

    private var leaves: (() -> Void)? {
        guard run.subagent != nil else { return nil }
        if run.panelFull { return { run.panelFull = false } }
        if run.subagents.count > 1 { return { run.leaveSubagent() } }
        return { run.panel = nil }
    }
}
