import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// The page of a task or a chat, the same for both: its bar, what goes over the conversation (a
/// team's timeline), the conversation, and beside it a panel for what someone did, the changes, the
/// plan and what was written. `pane` draws the tabs that differ between the two.
// @project-doc docs/architecture/20261206-macos_run_page.md#side_panel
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
                let beside = geo.size.width >= SideRoom.least
                HStack(spacing: 6) {
                    SessionCard(run: run, st: st, title: run.who("lead").name, info: st.session(.member("lead")), target: .member("lead"), note: note, place: .page)
                        .tourSpot(.session, run.store.tourStage)
                        .pane()
                    if beside, let open = run.panel {
                        side(open).pane().frame(width: min(geo.size.width * 0.44, SideRoom.most))
                    }
                }
                // What is asked for in the conversation is not left under the panel.
                .onChange(of: run.jump) { _, to in if !beside, to?.target == .member("lead") { run.panel = nil } }
                // Too narrow for both: over the conversation.
                .overlay(alignment: .trailing) {
                    if !beside, let open = run.panel {
                        side(open).pane().frame(width: min(480, geo.size.width))
                            .shadow(color: .black.opacity(0.28), radius: 22, y: 6)
                    }
                }
            }
        }
        // Esc leaves a replay first, then the panel.
        .onExitCommand { if run.isReplaying { run.replay = nil } else { run.panel = nil } }
    }

    private func side(_ open: RunPanel) -> some View {
        SidePanel(run: run, st: run.shown, open: open, plan: plan) {
            switch open {
            case .changes: ChangesPane(run: run, st: run.shown)
            case .files: FilesPane(run: run, st: run.shown)
            default: pane(open)
            }
        }
    }
}

enum SideRoom {
    /// With less room than this, the panel goes over the conversation.
    static let least: CGFloat = 820
    /// How wide the panel gets beside it.
    static let most: CGFloat = 520
}

/// The panel beside a conversation: its tabs, and what the open one shows.
struct SidePanel<Content: View>: View {
    let run: RecordModel
    let st: Served.Record
    let open: RunPanel
    let plan: String
    @ViewBuilder let content: Content

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 2) {
                if let focus = run.focus { tab(focus, name(focus)) }
                tab(.changes, L.text("改动"))
                tab(.plan, plan)
                tab(.files, L.text("产出"))
                // Asked for from the menu or an event, not looked at every day.
                if open == .audit { tab(.audit, L.text("审计")) }
                Spacer(minLength: 4)
                IconButton(symbol: "xmark", label: L.text("关闭面板（esc）"), size: 11) { run.panel = nil }
            }
            .padding(.horizontal, 8).padding(.vertical, 6)
            .overlay(alignment: .bottom) { Color.line.frame(height: 1) }
            content.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
        .accessibilityElement(children: .contain)
    }

    private func tab(_ panel: RunPanel, _ title: String) -> some View {
        let on = panel == open
        return Button { run.panel = panel } label: {
            Text(verbatim: title).font(.ui(13, on ? .medium : .regular)).foregroundStyle(on ? Color.ink : .dim).lineLimit(1)
                .padding(.horizontal, 10).frame(minHeight: 26)
                .background(on ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func name(_ focus: RunPanel) -> String {
        switch focus {
        case .subtask(let id): "\(id) \(run.who(st.subtasks[id]?.member ?? "").name)"
        case .member(let id): run.who(id).name
        default: ""
        }
    }
}

/// What a panel's tab shows, scrolling inside it.
package struct PanelScroll<Content: View>: View {
    @ViewBuilder let content: Content
    package init(@ViewBuilder content: () -> Content) { self.content = content() }

    package var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) { content }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 16).padding(.top, 14).padding(.bottom, 24)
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
            ForEach(page.reports, id: \.artifact) { ReportRow(run: run, report: $0) }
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
                run.changesOf = output.path
                run.panel = .changes
            } else {
                DocumentWindow.open(run: run, path: output.path, title: output.name)
            }
        }
        .help(L.text("\(L.tilde(output.path)) · 尝试 \(output.attempt) · sha256 \(output.hash)…"))
    }
}
