import AppKit
import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Reviewing a subtask's changes, or the whole run's, inside Janus: the diff file by file, a comment on any line, and the
/// comments sent back as one message, to the lead (which decides: reply, redo, or accept) or to
/// the agent that did the subtask.
// @project-doc docs/architecture/20261206-macos_run_page.md#diff_review
package enum DiffWindow {
    @MainActor
    package static func open(run: RecordModel, output: Output) {
        let review = DiffReview(run: run, output: output)
        let windows = run.store.services.windows
        windows.reviewing(review)
        let title = output.ofRun ? L.text("审阅整个任务的改动 · \(output.name)") : L.text("审阅 \(output.subtask) 的改动 · \(output.name)")
        windows.diffs.show(output.path, title: title, DiffReviewView(run: run, output: output, review: review).appEnvironment(run.store.services))
    }
}

struct DiffReviewView: View {
    let run: RecordModel
    let output: Output
    @Bindable var review: DiffReview
    @Local private var selected: Int?
    @Local private var hovered: Int?
    @Local private var editing: Int?
    @Local private var draft = ""
    /// The person's comments, by the id of the line each is on.
    @Local private var comments: [Int: String] = [:]
    @Local private var summary = ""
    @Local private var sent: String?

    var body: some View {
        VStack(spacing: 0) {
            if let error = review.list.problem {
                ProblemPage(problem: error, store: run.store) { review.list = .loading; await review.load() }
            } else if let list = review.list.value {
                HSplitView {
                    fileList(list).frame(minWidth: 200, idealWidth: 240, maxWidth: 320)
                    ScrollView { hunks.padding(16) }.frame(minWidth: 420).background(Color.pane)
                }
            } else {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            Divider()
            footer
        }
        .background(Color.pane)
        // A search waits for the typing to pause: each one reads the whole diff.
        .task(id: review.query, debounce: review.query.isEmpty ? .zero : .milliseconds(300)) {
            await review.load()
            if let id = selected, !files.contains(where: { $0.id == id }) { selected = nil }
        }
        .onChange(of: selected) { _, id in if let id { Task { await review.loadFile(id) } } }
    }

    private var files: [DiffFile] { review.list.value?.files ?? [] }

    @ViewBuilder private func fileList(_ list: DiffList) -> some View {
        VStack(spacing: 0) {
            // A diff with more files than one list holds is searched by path.
            if list.searchable(review.query) {
                TextField(L.text("按路径搜索文件"), text: $review.query).field().padding(8)
            }
            List(selection: $selected) {
                Section(list.heading(searching: !review.query.isEmpty)) {
                    ForEach(list.files) { f in
                        HStack {
                            Text((f.path as NSString).lastPathComponent).lineLimit(1)
                            Spacer()
                            if f.untracked { Text(L.text("新文件")).font(.fine).foregroundStyle(.secondary) }
                            else { Counts(added: f.added, removed: f.removed) }
                        }
                        .help(f.path)
                        .tag(f.id)
                    }
                }
            }
            .listStyle(.sidebar)
            .scrollContentBackground(.hidden)
        }
        .background(Color.base)
    }

    @ViewBuilder private var hunks: some View {
        let shown = selected.map { id in files.filter { $0.id == id } } ?? files
        LazyVStack(alignment: .leading, spacing: 18) {
            ForEach(shown) { f in
                Card(padding: 0, spacing: 0) {
                    HStack {
                        Text(f.path).font(.mono.weight(.semibold)).textSelection(.enabled)
                        Spacer()
                        if !f.untracked { Counts(added: f.added, removed: f.removed) }
                    }
                    .padding(.horizontal, 12).padding(.vertical, 9)
                    Divider()
                    if let hunks = f.hunks {
                        if f.untracked && hunks.isEmpty {
                            Text(L.text("新文件，没有可显示的文本改动；内容在工作目录里查看。")).font(.note).foregroundStyle(.secondary).padding(12)
                        }
                        ForEach(hunks) { h in
                            Text(h.header).font(.mono(12)).foregroundStyle(.secondary)
                                .padding(.horizontal, 12).padding(.vertical, 4)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .background(Color.dim.opacity(0.06))
                            ForEach(h.lines) { l in row(f, l) }
                        }
                        if f.cut > 0 {
                            Text(L.text("还有 \(f.cut) 行没有显示，完整内容在工作目录里查看。")).font(.note).foregroundStyle(.secondary).padding(12)
                        }
                    } else {
                        // Its hunks were left out of the list: read when it is opened.
                        HStack {
                            Text(L.text("\(f.lines) 行改动")).font(.note).foregroundStyle(.secondary)
                            Button(L.text("显示")) { Task { await review.loadFile(f.id) } }.buttonStyle(.link)
                        }
                        .padding(12)
                    }
                }
            }
        }
    }

    @ViewBuilder private func row(_ f: DiffFile, _ l: DiffFile.Line) -> some View {
        let tint: Color = l.kind == .added ? Color.add : l.kind == .removed ? Color.del : .clear
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Text(verbatim: l.old.map(String.init) ?? "").frame(width: 40, alignment: .trailing)
                Text(verbatim: l.new.map(String.init) ?? "").frame(width: 40, alignment: .trailing)
                // Hover a line to comment on it.
                Button { editing = l.id; draft = comments[l.id] ?? "" } label: {
                    Image(systemName: "plus.bubble.fill").foregroundStyle(Color.ink)
                }
                .buttonStyle(.plain).frame(width: 24)
                .opacity(hovered == l.id && run.canAct ? 1 : 0)
                .help(L.text("对这一行写审阅意见"))
                .accessibilityLabel(L.text("对这一行写审阅意见"))
                Text(verbatim: (l.kind == .added ? "+" : l.kind == .removed ? "−" : " ") + l.text)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .font(.mono(12.5))
            .foregroundStyle(l.kind == .context ? Color.ink.opacity(0.8) : Color.ink)
            .padding(.vertical, 1.5)
            .background(tint.opacity(0.1))
            .contentShape(Rectangle())
            .onHover { hovered = $0 ? l.id : (hovered == l.id ? nil : hovered) }
            if editing == l.id {
                VStack(alignment: .trailing, spacing: 6) {
                    TextField(L.text("这一行要怎么改"), text: $draft, axis: .vertical).field().lineLimit(1...5)
                    HStack {
                        if comments[l.id] != nil { Button(L.text("删除"), role: .destructive) { comments[l.id] = nil; editing = nil } }
                        Button(L.text("取消")) { editing = nil }.keyboardShortcut(.cancelAction)
                        Button(L.text("添加")) {
                            let t = draft.trimmingCharacters(in: .whitespacesAndNewlines)
                            comments[l.id] = t.isEmpty ? nil : t
                            editing = nil
                        }
                        .buttonStyle(.primary).keyboardShortcut(.defaultAction)
                    }
                }
                .padding(10)
                .background(Color.up2)
            } else if let c = comments[l.id] {
                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: "text.bubble").foregroundStyle(Color.ink)
                    Text(c).font(.note).frame(maxWidth: .infinity, alignment: .leading)
                    IconButton(symbol: "square.and.pencil", label: L.text("编辑这条意见"), size: 11) { editing = l.id; draft = c }
                }
                .padding(.horizontal, 12).padding(.vertical, 8)
                .background(Color.up2)
            }
        }
    }

    private var footer: some View {
        let member = run.state.subtasks[output.subtask]?.member ?? ""
        let name = run.who(member).name
        let ready = !comments.isEmpty || !summary.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        return HStack(spacing: 10) {
            TextField(L.text("总体意见（可选）"), text: $summary).field()
            Text(verbatim: L.text("\(comments.count) 条意见")).font(.note).foregroundStyle(.secondary).fixedSize()
            if let sent { Text(sent).font(.note).foregroundStyle(Color.add).fixedSize() }
            // The whole run's diff has no one agent behind it: its review goes to the lead.
            if !output.ofRun {
                Button(L.text("发给\(name)")) { send(to: member, label: name) }
                    .disabled(!run.canAct || !ready || member.isEmpty)
                    .help(L.text("直接发给做这个子任务的协作者：在线就插进这一轮，不在线就下次会话带给它"))
            }
            Button(L.text("交给负责人")) { send(to: "lead", label: L.text("负责人")) }
                .buttonStyle(.primary)
                .disabled(!run.canAct || !ready)
                .help(run.canAct ? L.text("负责人读完决定：让协作者修改、重做，或者自己处理") : L.text("这个任务已经结束，不能再发消息"))
        }
        .padding(12)
        .background(Color.up)
    }

    /// The comments as one message, written by the server in the run's language
    /// (`POST /api/runs/{id}/diff/message`), sent as any message.
    private func send(to member: String, label: String) {
        let body: JSON = ["path": JSON(output.path), "summary": JSON(summary),
                          "comments": JSON.array(comments.map { ["line": JSON($0.key), "text": JSON($0.value)] })]
        Task {
            do {
                let text = try await run.diffMessage(body)
                if await run.act(.message(.member(member), text: text, images: [])) {
                    comments = [:]; summary = ""; sent = L.text("已发给\(label)")
                }
            } catch {
                run.store.fail(error)
            }
        }
    }
}
