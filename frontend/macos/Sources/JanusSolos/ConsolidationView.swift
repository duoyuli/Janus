import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// One consolidation of a project's memory: the session that did it, and beside it what it came to,
/// memory by memory, to look at and to undo.
// @project-doc docs/architecture/20261206-macos_screens.md#consolidation_page
package struct ConsolidationView: View {
    let run: RecordModel
    let memory: MemoryStore

    package init(run: RecordModel, memory: MemoryStore) {
        self.run = run
        self.memory = memory
    }

    package var body: some View {
        let st = run.shown, me = run.who("lead")
        VStack(spacing: 6) {
            Bar {
                if let project = run.store.project(run.projectId) {
                    Crumb(project.name) { run.store.open(.project(project.id)) }
                    Crumb(L.text("项目记忆")) { run.store.open(.memory(project.id)) }
                }
                Text(st.page.title).font(.strong)
            }
            HStack(spacing: 6) {
                SessionCard(run: run, st: st, title: me.name, info: st.session(.member("lead")), target: .member("lead"), chrome: false)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .pane()
                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        outcome(st)
                        ConsolidationChanges(memory: memory, run: run.id)
                    }
                    .padding(20)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .scrollBounceBehavior(.basedOnSize)
                .frame(minWidth: 280, idealWidth: 360, maxWidth: 360)
                .pane()
            }
        }
        .task(id: run.id) { await memory.loadConsolidationChanges(run.id) }
    }

    /// What it came to: the agent's words once it is done, or why it stopped short.
    @ViewBuilder private func outcome(_ st: Served.Record) -> some View {
        if let done = st.consolidated["text"].string {
            Text(done).fixedSize(horizontal: false, vertical: true).selectable()
        } else if let unfinished = st.page.unfinished {
            // The agent's words, when it failed with some, are the problem under the server's line.
            if let p = st.run.problem { ProblemNote(problem: p.within(unfinished), store: run.store) } else { Note(text: unfinished, tone: .amber) }
        } else {
            EmptyNote(L.text("正在整理。改了什么会列在这里。"))
        }
    }
}

/// What a consolidation changed, memory by memory: what it did and why, the memory before and after
/// when opened, and undoing the whole of it.
private struct ConsolidationChanges: View {
    let memory: MemoryStore
    let run: String

    var body: some View {
        let view = memory.consolidationChanges[run] ?? .null
        let changes = view["changes"].array
        if !changes.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                BlockTitle(L.text("改了 \(changes.count) 条")) {
                    if view["canUndo"].truthy {
                        Button(L.text("撤销这次整理…")) { Task { await memory.undoConsolidation(run) } }
                            .buttonStyle(.line).controlSize(.small)
                            .help(L.text("改写的记忆回到整理之前，删掉的恢复；之后又改过的不动"))
                    }
                }
                if let undone = view["undone"].string { Note(text: undone) }
                VStack(spacing: 0) { ForEach(changes, id: \.self) { ChangeRow(change: $0) } }
            }
        }
    }
}

private struct ChangeRow: View {
    let change: JSON
    @Local private var open = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Line(action: { open.toggle() }) { Tag(change["did"].str) } content: {
                TwoLines(change["title"].str, [change["reason"].str, change["state"].str].filter { !$0.isEmpty }.joined(separator: "\n"))
            } trail: {
                DisclosureChevron(open: open)
            }
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
            if open {
                VStack(alignment: .leading, spacing: 10) {
                    side(L.text("之前"), change["before"])
                    side(L.text("之后"), change["after"])
                }
                .padding(.horizontal, 8).padding(.bottom, 12)
            }
        }
    }

    /// One side of a change: the memory's title and body, or that there was none.
    private func side(_ name: String, _ m: JSON) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(name).foregroundStyle(Color.faint)
            if m.isNull {
                Text(L.text("（没有）")).foregroundStyle(Color.faint)
            } else {
                Text(m["title"].str).fontWeight(.medium)
                Text(m["body"].str).foregroundStyle(Color.dim)
            }
        }
        .font(.note)
        .fixedSize(horizontal: false, vertical: true)
        .selectable()
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
