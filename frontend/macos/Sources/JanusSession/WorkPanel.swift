import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// A piece of work handed out, in the panel beside the conversation that did: its own conversation,
/// with a composer of its own, its changes and what it wrote. `pane` draws the tabs that differ
/// between a chat and a task; with none open, what stands in for the conversation while it waits
/// in the queue (`queued`).
package struct WorkPanel<Pane: View>: View {
    /// The conversation it is shown beside.
    let host: RecordModel
    let work: RecordModel
    /// What the plan's tab is called; nil without one.
    let plan: String?
    let queued: Bool
    @ViewBuilder let pane: (RunPanel?) -> Pane

    package init(host: RecordModel, work: RecordModel, plan: String?, queued: Bool, @ViewBuilder pane: @escaping (RunPanel?) -> Pane) {
        self.host = host
        self.work = work
        self.plan = plan
        self.queued = queued
        self.pane = pane
    }

    package var body: some View {
        let st = work.shown
        SidePanel(tabs: tabs(st), open: work.panel, full: Bindable(host).panelFull, pick: { work.panel = $0 }, close: { host.panel = nil }) {
            if let err = work.loadError, !work.loaded {
                ProblemPage(problem: err, store: work.store) { await work.read() }
            } else if !work.loaded {
                ProgressView(L.text("正在读取…")).frame(maxHeight: .infinity)
            } else {
                switch work.panel {
                case .changes: ChangesPane(run: work, st: st)
                case .files: FilesPane(run: work, st: st)
                case .subagent: SubagentPane(host: work)
                case nil where !queued:
                    SessionCard(run: work, st: st, title: name, info: st.session(.member("lead")), target: .member("lead"), note: st.page.note ?? "", place: .work)
                default: pane(work.panel)
                }
            }
        }
    }

    private var name: String { host.shown.page.dispatched?.item(work.id)?.who ?? work.who("lead").name }

    /// What there is to look at: a tab with nothing under it is left out of the narrow row.
    private func tabs(_ st: Served.Record) -> [PanelTab] {
        let page = st.page
        let wrote = !(page.reports.isEmpty && page.delivered.isEmpty && page.written.isEmpty && page.files.isEmpty)
        return [PanelTab(nil, name), work.focus.map { PanelTab($0, work.name(of: $0)) }].compactMap { $0 } + work.subagentTabs + [PanelTab(.changes, L.text("改动")),
                plan.map { PanelTab(.plan, $0) }, wrote || work.panel == .files ? PanelTab(.files, L.text("产出")) : nil,
                work.panel == .audit ? PanelTab(.audit, L.text("审计")) : nil].compactMap { $0 }
    }
}
