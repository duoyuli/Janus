import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// The page of a task or a chat, the same for both: its bar, what goes over the conversation (a
/// team's timeline), the conversation, and beside it a panel for what someone did, the changes, the
/// plan and what was written. `pane` draws the tabs that differ between the two.
// @project-doc docs/architecture/20261031-frontend.md#pages
package struct SessionPage<Above: View, Pane: View>: View {
    let run: RecordModel
    /// What the plan's tab is called: a task's holds its acceptance criteria.
    let plan: String
    /// In the composer, after the settings: who hears it, or where they work.
    let note: String
    @ViewBuilder let above: Above
    @ViewBuilder let pane: (RunPanel) -> Pane

    package init(run: RecordModel, plan: String, note: String, @ViewBuilder above: () -> Above, @ViewBuilder pane: @escaping (RunPanel) -> Pane) {
        self.run = run
        self.plan = plan
        self.note = note
        self.above = above()
        self.pane = pane
    }

    package var body: some View {
        let st = run.shown
        VStack(spacing: 6) {
            SessionBar(run: run, st: st, plan: plan)
            above
            GeometryReader { geo in
                PanelBeside(width: geo.size.width, open: run.panel != nil, full: run.panelFull) {
                    SessionCard(run: run, st: st, title: run.who("lead").name, info: st.session(.member("lead")), target: .member("lead"), note: note, place: .page)
                        .tourSpot(.session, run.store.tourStage)
                        .pane()
                } panel: {
                    if let open = run.panel { side(open).pane() }
                }
                // What is asked for in the conversation is not left under the panel.
                .onChange(of: run.jump) { _, to in
                    guard to?.target == .member("lead") else { return }
                    run.panelFull = false
                    if PanelRoom.narrow(geo.size.width) { run.panel = nil }
                }
            }
        }
        // Esc leaves a replay first, then the full page, then the panel.
        // Beside a piece of work handed out, what its own tab shows goes before the panel does.
        .onEsc(perform: leaves)
    }

    private var leaves: (() -> Void)? {
        // Esc leaves the tour, which lies over the whole window.
        if run.store.tourStage != nil { return nil }
        if run.isReplaying { return { run.replay = nil } }
        guard run.panel != nil else { return nil }
        if run.panelFull { return { run.panelFull = false } }
        if run.subagents.count > 1 { return { run.leaveSubagent() } }
        if let work = run.work, work.subagents.count > 1 { return { work.leaveSubagent() } }
        if let work = run.work, work.panel != nil { return { work.panel = nil } }
        return { run.panel = nil }
    }

    @ViewBuilder private func side(_ open: RunPanel) -> some View {
        if case .work = open {
            // Its own tabs, and what is this conversation's not among them.
            pane(open)
        } else {
            SidePanel(tabs: tabs(open), open: open, full: Bindable(run).panelFull, pick: { run.panel = $0 }, close: { run.panel = nil }) {
                switch open {
                case .changes: ChangesPane(run: run, st: run.shown)
                case .files: FilesPane(run: run, st: run.shown)
                case .subagent: SubagentPane(host: run)
                default: pane(open)
                }
            }
        }
    }

    private func tabs(_ open: RunPanel) -> [PanelTab] {
        [run.focus.map { PanelTab($0, run.name(of: $0)) }].compactMap { $0 } + run.subagentTabs + [PanelTab(.changes, L.text("改动")), PanelTab(.plan, plan), PanelTab(.files, L.text("产出")),
         // Asked for from the menu or an event, not looked at every day.
         open == .audit ? PanelTab(.audit, L.text("审计")) : nil].compactMap { $0 }
    }
}

extension RecordModel {
    /// What the tab of someone's work is called.
    func name(of focus: RunPanel) -> String {
        switch focus {
        case .subtask(let id): "\(id) \(who(shown.subtasks[id]?.member ?? "").name)"
        case .member(let id): who(id).name
        default: ""
        }
    }
}

/// A tab of the panel beside a conversation; `part` nil is the conversation of the work shown there (`WorkPanel`).
struct PanelTab: Hashable {
    let part: RunPanel?
    let title: String

    init(_ part: RunPanel?, _ title: String) {
        self.part = part
        self.title = title
    }
}

/// The panel beside a conversation: its tabs, and what the open one shows.
struct SidePanel<Content: View>: View {
    let tabs: [PanelTab]
    let open: RunPanel?
    @Binding var full: Bool
    let pick: (RunPanel?) -> Void
    let close: () -> Void
    @ViewBuilder let content: Content
    @Local private var probes = UUID()

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 2) {
                ForEach(tabs, id: \.self) { tab($0) }
                Spacer(minLength: 4)
                PanelFullButton(full: $full)
                IconButton(symbol: "xmark", label: L.text("关闭面板（esc）"), size: .small, action: close)
                    .probedButton(L.text("关闭面板（esc）"), id: probes, action: close)
            }
            .padding(.horizontal, 8).padding(.vertical, 6)
            .overlay(alignment: .bottom) { Color.line.frame(height: 1) }
            content.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
        .accessibilityElement(children: .contain)
    }

    private func tab(_ tab: PanelTab) -> some View {
        let on = tab.part == open
        return Button { pick(tab.part) } label: {
            Text(verbatim: tab.title).font(.note.weight(on ? .medium : .regular)).foregroundStyle(on ? Color.ink : .dim).lineLimit(1)
                .padding(.horizontal, 10).frame(minHeight: 26)
                .background(on ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// What a panel's tab shows, scrolling inside it.
package struct PanelScroll<Content: View>: View {
    @ViewBuilder let content: Content
    package init(@ViewBuilder content: () -> Content) { self.content = content() }

    package var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) { content }
                .frame(maxWidth: PanelRoom.text, alignment: .leading)
                .padding(.horizontal, 16).padding(.top, 14).padding(.bottom, 24)
                .frame(maxWidth: .infinity)
        }
    }
}

/// What the work wrote: what the deliveries hand over, the pages published, the documents written
/// outside Git and not delivered yet, each subtask's own files. Files only read are not listed.
struct FilesPane: View {
    let run: RecordModel
    let st: Served.Record

    var body: some View {
        let page = st.page
        PanelScroll {
            if page.reports.isEmpty, page.delivered.isEmpty, page.written.isEmpty, page.files.isEmpty {
                EmptyNote(L.text("它写的文档、网页和报告会出现在这里。"))
            }
            ForEach(page.reports, id: \.artifact) { ArtifactCard(run: run, card: $0, place: .files).padding(.vertical, 4) }
            ForEach(page.delivered + page.written, id: \.path) { d in
                DocRow(name: d.name, detail: d.dir) { DocumentWindow.open(run: run, path: d.path, title: d.name) }.help(L.tilde(d.path))
            }
            ForEach(page.files, id: \.seq) { OutputRow(run: run, output: $0) }
        }
    }
}

/// A subtask's output: its changes to review in the panel, a file to open.
package struct OutputRow: View {
    let run: RecordModel
    let output: Output
    package init(run: RecordModel, output: Output) {
        self.run = run
        self.output = output
    }

    package var body: some View {
        DocRow(name: output.name, detail: [output.subtask, output.desc].filter { !$0.isEmpty }.joined(separator: " · "), symbol: output.isDiff ? "plusminus" : "doc.text") {
            if output.isDiff {
                run.showChanges(of: output)
            } else {
                DocumentWindow.open(run: run, path: output.path, title: output.name)
            }
        }
        .help(L.text("\(L.tilde(output.path)) · 尝试 \(output.attempt) · sha256 \(output.hash)…"))
    }
}
