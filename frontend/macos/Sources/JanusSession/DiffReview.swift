import AppKit
import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Reviewing a subtask's changes, or the whole run's, inside Janus: the diff file by file, a comment on any line, and the
/// comments sent back as one message, to the lead (which decides: reply, redo, or accept) or to
/// the agent that did the subtask. The panel and the window of its own show the same review.
package enum DiffWindow {
    @MainActor
    package static func open(run: RecordModel, output: Output) {
        let review = run.review(output)
        let windows = run.store.services.windows
        windows.reviewing(review)
        let title = run.isChat ? L.text("审阅副本里的改动 · \(run.shown.page.title)") : output.ofRun ? L.text("审阅整个任务的改动 · \(output.name)") : L.text("审阅 \(output.subtask) 的改动 · \(output.name)")
        windows.diffs.show(output.path, title: title, DiffReviewView(run: run, review: review) { EmptyView() }.background(Color.pane).janusLook().appEnvironment(run.store.services))
    }
}

/// One diff to read and comment on, with `top` over its files in the same scroll.
struct DiffReviewView<Top: View>: View {
    let run: RecordModel
    @Bindable var review: DiffReview
    /// Opens the review in a window of its own, from a chat's first heading.
    var inWindow: (() -> Void)?
    @ViewBuilder let top: Top
    /// Files the person opened or folded; the first starts open.
    @Local private var opened: [Int: Bool] = [:]
    @Local private var sent: String?

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    top
                    if let error = review.list.problem {
                        ProblemNote(problem: error, store: run.store) { review.list = .loading; await review.load() }
                    } else if let list = review.list.value {
                        // A diff with more files than one list holds is searched by path.
                        if list.searchable(review.query) {
                            TextField(L.text("按路径搜索文件"), text: $review.query).field().padding(.bottom, 6)
                            Text(list.heading(searching: !review.query.isEmpty)).font(.note).foregroundStyle(Color.faint).padding(.bottom, 6)
                        }
                        // Not by number, which is a line's too: the lazy list drops one of the two.
                        let top = first(list)?.id
                        if run.isChat {
                            let groups = list.ofCopy(searching: !review.query.isEmpty)
                            ForEach(groups, id: \.title) { g in
                                heading(g.title, first: g == groups.first)
                                ForEach(g.files, id: \.row) { file($0, first: $0.id == top) }
                            }
                        } else {
                            ForEach(list.files, id: \.row) { file($0, first: $0.id == top) }
                        }
                        if !list.files.isEmpty, takesComments, review.comments.isEmpty {
                            Text(L.text("点一行写评论，写完一起发过去。")).font(.note).foregroundStyle(Color.faint).padding(.top, 12)
                        }
                    } else {
                        ProgressView().controlSize(.small).frame(maxWidth: .infinity).padding(.top, 30)
                    }
                    if let sent { Text(sent).font(.note).foregroundStyle(Color.dim).padding(.top, 12) }
                }
                .padding(.horizontal, 16).padding(.top, 4).padding(.bottom, 20)
            }
            if !review.comments.isEmpty { footer }
        }
        // A search waits for the typing to pause: each one reads the whole diff.
        .task(id: review.query, debounce: review.query.isEmpty ? .zero : .milliseconds(300)) {
            await review.load()
            if let first = review.list.value.flatMap(first), first.hunks == nil { await review.loadFile(first.id) }
        }
    }

    /// The file on top, which starts open.
    private func first(_ list: DiffList) -> DiffFile? {
        run.isChat ? list.ofCopy(searching: !review.query.isEmpty).first?.files.first : list.files.first
    }

    private func heading(_ title: String, first: Bool) -> some View {
        HStack(spacing: 4) {
            Text(verbatim: title).font(.note).foregroundStyle(Color.dim).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            if first, let inWindow { IconButton(symbol: "arrow.up.forward.square", label: L.text("在单独的窗口里审阅"), action: inWindow) }
        }
        .frame(minHeight: 34)
        .padding(.top, first ? 0 : 14)
    }

    /// The lead, or the one who did it, still hears what is written here.
    private var takesComments: Bool { !run.isReplaying && run.state.session(.member("lead")).mode.enabled }

    @ViewBuilder private func file(_ f: DiffFile, first: Bool) -> some View {
        let open = opened[f.id] ?? (first || hasComments(f))
        FileLine(path: f.path, added: f.added, removed: f.removed, note: f.untracked ? L.text("新文件") : "", open: open) {
            opened[f.id] = !open
            if !open { Task { await review.loadFile(f.id) } }
        }
        .help(f.path)
        if open {
            if let hunks = f.hunks {
                if f.untracked && hunks.isEmpty {
                    Text(L.text("新文件，没有可显示的文本改动；内容在工作目录里查看。")).font(.note).foregroundStyle(Color.dim).padding(.bottom, 10)
                }
                ForEach(hunks) { h in
                    Text(h.header).font(.monoFine).foregroundStyle(Color.faint).lineLimit(1)
                        .padding(.horizontal, 10).padding(.vertical, 4)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.base)
                        // Not the hunk's number, for the same reason.
                        .id("hunk \(h.id)")
                    ForEach(h.lines) { row($0) }
                }
                if f.cut > 0 {
                    Text(L.text("还有 \(f.cut) 行没有显示，完整内容在工作目录里查看。")).font(.note).foregroundStyle(Color.dim).padding(.vertical, 8)
                }
                Color.clear.frame(height: 10)
            } else {
                // Its hunks were left out of the list: on their way since it was opened.
                ProgressView().controlSize(.small).padding(.leading, 17).padding(.bottom, 10)
            }
        }
    }

    private func hasComments(_ f: DiffFile) -> Bool {
        f.hunks?.contains { $0.lines.contains { review.comments[$0.id] != nil || review.typed[$0.id] != nil } } ?? false
    }

    @ViewBuilder private func row(_ l: DiffFile.Line) -> some View {
        let tint: Color = l.kind == .added ? .add : l.kind == .removed ? .del : .clear
        Button { if takesComments { review.edit(l.id) } } label: {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(verbatim: (l.new ?? l.old).map(String.init) ?? "").foregroundStyle(Color.faint(on: l.kind != .context)).frame(width: 34, alignment: .trailing)
                Text(verbatim: (l.kind == .added ? "+ " : l.kind == .removed ? "− " : "  ") + l.text)
                    .foregroundStyle(l.kind == .context ? Color.dim : .ink)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .font(.mono)
            .padding(.trailing, 8).padding(.vertical, 1.5)
            .background(tint.opacity(0.12))
            .background(Color.base)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(0)
        .help(takesComments ? L.text("对这一行写评论") : "")
        .contextMenu { Button(L.text("复制这一行")) { run.store.services.effects.copy(l.text) } }
        if review.editing == l.id {
            VStack(alignment: .trailing, spacing: 8) {
                TextField(L.text("这一行要怎么改"), text: Binding(get: { review.draft(l.id) }, set: { review.type($0, on: l.id) }), axis: .vertical).lineLimit(1...5).padding(.vertical, 8).field()
                HStack(spacing: 8) {
                    if review.comments[l.id] != nil { Button(L.text("删除"), role: .destructive) { review.removeComment(l.id) }.buttonStyle(.line) }
                    Button(L.text("取消")) { review.stopEditing(l.id) }.buttonStyle(.line).keyboardShortcut(.cancelAction)
                    Button(L.text("加上评论")) {
                        review.addComment(l.id)
                        sent = nil
                    }
                    .buttonStyle(.primary).keyboardShortcut(.defaultAction)
                }
                .controlSize(.small)
            }
            .padding(10)
            .background(Color.up2)
        } else if let c = review.typed[l.id] ?? review.comments[l.id] {
            Button { review.edit(l.id) } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(c).multilineTextAlignment(.leading)
                    if review.typed[l.id] != nil { Text(L.text("还没加上，点这里接着写")).font(.note).foregroundStyle(Color.you) }
                }
                .padding(.horizontal, 12).padding(.vertical, 8)
                    .frame(maxWidth: .infinity, alignment: .leading).background(Color.up2).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(L.text("改这条评论"))
        }
    }

    private var footer: some View {
        let output = review.output
        let member = run.state.subtasks[output.subtask]?.member ?? ""
        return VStack(alignment: .leading, spacing: 8) {
            TextField(L.text("总体意见（可选）"), text: $review.summary).field()
            HStack(spacing: 8) {
                Text(verbatim: L.text("\(review.comments.count) 条评论")).font(.note).foregroundStyle(Color.dim).fixedSize()
                Spacer(minLength: 8)
                // The whole run's diff has no one agent behind it: its review goes to the lead.
                if !output.ofRun, !member.isEmpty, member != "lead" {
                    let name = run.who(member).name
                    Button(L.text("发给\(name)")) { send(to: member, label: name) }.buttonStyle(.line)
                        .help(L.text("直接发给做这个子任务的协作者：在线就插进这一轮，不在线就下次会话带给它"))
                }
                if run.isChat {
                    let name = run.who("lead").name
                    Button(L.text("发给\(name)")) { send(to: "lead", label: name) }.buttonStyle(.primary)
                } else {
                    Button(L.text("一起发给负责人")) { send(to: "lead", label: L.text("负责人")) }.buttonStyle(.primary)
                        .help(L.text("负责人读完决定：让协作者修改、重做，或者自己处理"))
                }
            }
            .disabled(!takesComments)
        }
        .padding(.horizontal, 16).padding(.vertical, 12)
        .overlay(alignment: .top) { Color.line.frame(height: 1) }
    }

    /// The comments as one message, written by the server in the run's language
    /// (`POST /api/runs/{id}/diff/message`), sent as any message.
    private func send(to member: String, label: String) {
        let body: JSON = ["path": JSON(review.output.path), "summary": JSON(review.summary),
                          "comments": JSON.array(review.comments.map { ["line": JSON($0.key), "text": JSON($0.value)] })]
        Task {
            do {
                let text = try await run.diffMessage(body)
                if await run.act(.message(.member(member), text: text, images: [])) {
                    review.comments = [:]; review.summary = ""; sent = L.text("已发给\(label)")
                    // An earlier diff gives way to the newest now, and this line with it.
                    if review.output.ofRun, !run.shown.page.diffs.contains(review.output), let sent { run.store.show(sent) }
                }
            } catch {
                run.store.fail(error)
            }
        }
    }
}

/// The panel's changes: which branch they go to, then the whole task's diff or one subtask's to
/// review; of a chat, what its one person changed, to read.
struct ChangesPane: View {
    let run: RecordModel
    let st: Served.Record

    var body: some View {
        let diffs = st.page.diffs
        if let output = run.reviewed(diffs) {
            DiffReviewView(run: run, review: run.review(output), inWindow: { DiffWindow.open(run: run, output: output) }) {
                place
                if !run.isChat {
                    HStack(spacing: 4) {
                        if diffs.count > 1 {
                            OptionMenu(label(output), help: L.text("看哪一部分的改动")) {
                                ForEach(diffs, id: \.path) { d in
                                    Button { run.changesOf = d.path } label: {
                                        if d == output || d.ofRun && output.ofRun { Label(label(d), systemImage: "checkmark") } else { Text(label(d)) }
                                    }
                                }
                            }
                            .padding(.leading, -8)
                        } else {
                            Text(label(output)).font(.note).foregroundStyle(Color.dim)
                        }
                        Spacer(minLength: 8)
                        IconButton(symbol: "arrow.up.forward.square", label: L.text("在单独的窗口里审阅")) { DiffWindow.open(run: run, output: output) }
                    }
                    .frame(minHeight: 34)
                }
                if !diffs.contains(output) {
                    Text(L.text("后来又有新的改动。这里还是你写评论时的那一份，评论发出去或删掉后换成最新的。"))
                        .font(.note).foregroundStyle(Color.you).fixedSize(horizontal: false, vertical: true).padding(.bottom, 8)
                }
            }
            // Another diff is another review, with its own files open.
            .id(output.path)
        } else {
            let files = st.session(.member("lead")).edited
            PanelScroll {
                place
                if files.isEmpty { EmptyNote(run.isChat ? L.text("它用编辑工具改的文件会显示在这里。") : L.text("还没有改动。")) }
                ForEach(Array(files.enumerated()), id: \.element.path) { i, f in
                    EditedFileRow(file: f, diffs: st.diffs, workdir: st.run.workdir, open: i == 0)
                }
            }
        }
    }

    @ViewBuilder private var place: some View {
        if let git = st.page.git { GitPlaceRow(run: run, git: git).padding(.vertical, 8) }
    }

    private func label(_ d: Output) -> String {
        d.ofRun ? L.text("整个任务") : "\(d.subtask) \(st.subtasks[d.subtask]?.title ?? d.name)"
    }
}

/// Where the run's code was made from and where its result goes, as the server words it, how to see
/// a result that went to a branch of its own, and the choice of where.
struct GitPlaceRow: View {
    let run: RecordModel
    let git: ServedPage.GitPlace

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            VStack(alignment: .leading, spacing: 4) {
                line(git.from, "arrow.triangle.branch")
                line(git.to, "arrow.turn.down.right")
                if let look = git.look {
                    Text(verbatim: look.text).padding(.top, 4).fixedSize(horizontal: false, vertical: true)
                    HStack(spacing: 6) {
                        Text(verbatim: look.command).font(.mono).foregroundStyle(Color.ink).selectable().lineLimit(2)
                        IconButton(symbol: "doc.on.doc", label: L.text("复制命令"), size: .small) {
                            run.store.services.effects.copy(look.command)
                            run.store.show(L.text("已复制"))
                        }
                    }
                }
            }
            .font(.note).foregroundStyle(Color.dim)
            .frame(maxWidth: .infinity, alignment: .leading)
            if git.targets.count > 1, !run.isReplaying {
                MoreMenu(label: L.text("结果合并到哪里")) { MergeTargets(run: run, git: git) }
            }
        }
    }

    private func line(_ text: String, _ symbol: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbol).font(.icon(.small)).frame(width: 14).accessibilityHidden(true)
            Text(verbatim: text).selectable().fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// The places a result can go, as menu items, the one chosen ticked.
struct MergeTargets: View {
    let run: RecordModel
    let git: ServedPage.GitPlace

    var body: some View {
        ForEach(git.targets, id: \.label) { t in
            Button { Task { await run.act(.served(t.body)) } } label: {
                if t.chosen { Label(t.label, systemImage: "checkmark") } else { Text(verbatim: t.label) }
            }
            .disabled(t.chosen)
        }
    }
}
