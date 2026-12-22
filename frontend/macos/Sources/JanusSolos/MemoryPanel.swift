import AppKit
import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// A team memory (its tile on the team page, the popover the tile opens), the
/// sheet to read and change one memory, and the page of a consolidation.

/// The memories of one team, in the popover of its tile on the team page: what its runs
/// kept for the runs after them. A memory is a row: its kind and title, how often it was found under
/// them, and why it needs a look when it does (as the server words and colours it); hovering shows
/// the line the index gives and who wrote it, clicking opens it. The memories that need a look can be
/// listed alone (`MemoryStore.memoryPanel`, so a test can open it and read what it lists). `leave`
/// closes the popover before a sheet or a page opens.
// @project-doc docs/architecture/20261206-macos_screens.md#team_memory
package struct MemoryPanel: View {
    let store: AppStore
    let memory: MemoryStore
    let team: Team
    var leave: () -> Void = {}
    @Local private var all = false
    @Local private var showTaken = false
    /// The widest kind drawn, so every title starts at the same place: a coloured kind is a dot and
    /// words, a grey one a capsule, and the two are not as wide.
    @Local private var kindWidth: CGFloat = 0
    /// The rows' own height: the list is as tall as its rows up to `maxList`, and shrinks with them
    /// when only the memories that need a look are listed, instead of keeping the room it had.
    @Local private var listHeight: CGFloat = 0

    package init(store: AppStore, memory: MemoryStore, team: Team, leave: @escaping () -> Void = {}) {
        self.store = store
        self.memory = memory
        self.team = team
        self.leave = leave
    }

    private static let shown = 5
    private static let maxList: CGFloat = 360

    /// The memories the popover lists: those that need a look when only they are asked for and
    /// there are any, else all of them.
    package static func listed(_ memories: [JSON], onlyAttention: Bool) -> [JSON] {
        let attention = memories.filter(MemoryText.needsAttention)
        return onlyAttention && !attention.isEmpty ? attention : memories
    }

    /// The link under the list that switches between all memories and those that need a look.
    package static func filterLabel(attention: Int, onlyAttention: Bool) -> String {
        onlyAttention ? L.text("看全部记忆") : L.text("需要关注的（\(attention)）")
    }

    package var body: some View {
        let id = team.id
        let memories = memory.memoryList(of: id)
        let c = memory.memories[id]?["consolidation"] ?? .null
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(L.text("团队记忆")).font(.headline)
                if !memories.isEmpty {
                    Text(verbatim: "\(memories.count)").font(.headline).foregroundStyle(.secondary).accessibilityLabel(L.text("\(memories.count) 条"))
                }
                HowItWorks(title: L.text("团队记忆"), lines: [
                    L.text("Agent 写的：负责人、协作者和值班在任务里记下之后还用得上的事（怎么跑测试、踩过的坑、为什么这样做、你提过的要求），每条记着谁在哪个任务里写的、依据哪些文件；写之前读过网页等外部内容的会标出来。"),
                    L.text("不会塞进每个任务的说明里：Agent 只知道这里有多少条，需要时按关键词检索，拿到最相关的几条，并看到依据的文件之后改没改过。它是记忆不是规则：用之前先核对，和共享资料冲突时以共享资料为准。"),
                    L.text("每条写着被检索过几次。依据的文件没了或变了、写了很久从没被用过、很久没再被用的，标成需要关注，整理时负责人先核对它们。"),
                    L.text("攒够 5 个交付的任务、且距上次超过一天，负责人自动整理一次：从这些任务里补上漏记的，合并重复的、改正过时的、删掉没用的；还没有记忆时也会整理，第一批记忆由此而来。也可以点右上角现在整理。整理改了什么可以逐条看、整次撤销，删掉的 30 天内可以恢复。"),
                    L.text("团队目录是 Git 仓库时，整理还会读提交记录：每次提交的说明、日期和改了哪些文件，不读代码改动和作者。还没有记忆时，团队一建好就由它整理出第一批；之后每次整理带上在 Janus 之外的新提交。提交说明是别人写的，由它记下的会标成读过外部内容。"),
                    L.text("你可以改、删、恢复更早的版本，或把一条加进共享资料，让它变成团队必须遵守的规则。"),
                ])
                Spacer()
                if let running = c["running"].string {
                    Button { leave(); store.open(.solo(running)) } label: { Pill(L.text("整理中"), .blue) }.buttonStyle(.plain).help(L.text("打开这次整理"))
                } else if c["canStart"].bool == true {
                    IconButton(symbol: "arrow.triangle.2.circlepath", label: L.text("现在整理"),
                               help: L.text("现在整理：由负责人从交付的任务里补上漏记的，合并重复的、改正过时的、删掉没用的记忆")) { Task { await memory.consolidate(id) } }
                }
            }
            if c["repository"].bool == true {
                TeamSwitch(store: store, team: team, key: "readCommits", label: L.text("整理时读仓库的提交记录"))
                    .help(L.text("读团队目录的 Git 提交记录：说明、日期和改了哪些文件，不读代码改动和作者"))
            }
            if memories.isEmpty {
                EmptyNote(L.text("还没有记忆。Agent 在任务里记下的、整理时从交付的任务和仓库的提交记录里补上的会出现在这里。"))
            } else {
                let attention = memories.filter(MemoryText.needsAttention)
                let onlyAttention = memory.memoryPanel?.team == id && memory.memoryPanel?.onlyAttention == true
                let listed = Self.listed(memories, onlyAttention: onlyAttention)
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        let rows = all ? listed : Array(listed.prefix(Self.shown))
                        ForEach(rows, id: \.self) { m in
                            Button { leave(); memory.editingMemory = m } label: {
                                HStack(alignment: .firstTextBaseline, spacing: 6) {
                                    Pill(m["kindLabel"].str, MemoryText.tone(m))
                                        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { kindWidth = max(kindWidth, $0) }
                                        .frame(minWidth: kindWidth, alignment: .leading)
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(m["title"].str).font(.callout).lineLimit(1).truncationMode(.tail)
                                        Text(m["usage"].str).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                    }
                                    Spacer(minLength: 0)
                                    if MemoryText.needsAttention(m) {
                                        Pill(m["attentionLabel"].str, MemoryText.attentionTone(m))
                                    }
                                    if !m["externalLabel"].str.isEmpty {
                                        Image(systemName: "globe").font(.caption).foregroundStyle(.secondary).accessibilityLabel(m["externalLabel"].str)
                                    }
                                }
                                .padding(.vertical, 5)
                                .contentShape(Rectangle())
                                .hoverable(Radius.control)
                            }
                            .buttonStyle(.plain)
                            .help(([m["hook"].str, MemoryText.source(m)] + MemoryText.facts(m)).joined(separator: "\n"))
                            if m != rows.last { Divider() }
                        }
                    }
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { listHeight = $0 }
                }
                .scrollBounceBehavior(.basedOnSize)
                .frame(height: min(listHeight, Self.maxList))
                if showTaken { TakenOutMemories(memory: memory, team: id) }
                HStack {
                    if listed.count > Self.shown {
                        Button(all ? L.text("收起") : L.text("展开全部（\(listed.count)）")) { all.toggle() }.buttonStyle(.link)
                    }
                    if !attention.isEmpty {
                        Button(Self.filterLabel(attention: attention.count, onlyAttention: onlyAttention)) {
                            memory.memoryPanel = MemoryPanelPlace(team: id, onlyAttention: !onlyAttention)
                        }
                        .buttonStyle(.link)
                            .help(L.text("依据的文件没了或变了、从没被用过或很久没被用的记忆，整理时负责人先核对它们"))
                    }
                    let taken = memory.memories[id]?["takenOut"].array.count ?? 0
                    if taken > 0 {
                        Button(showTaken ? L.text("收起整理删掉的") : L.text("整理删掉的（\(taken)）")) { showTaken.toggle() }.buttonStyle(.link)
                            .help(L.text("整理删掉的记忆，30 天内可以恢复"))
                    }
                    Spacer()
                    if c["running"].string == nil, let last = c["last"]["solo"].string {
                        Button(L.text("上次整理：\(L.dateTime(c["last"]["at"].double ?? 0))")) { leave(); store.open(.solo(last)) }.buttonStyle(.link)
                    }
                }
                .font(.caption)
            }
        }
    }
}

/// One memory, to read and change: what it is, its title, the line the index shows and the memory
/// itself; who wrote it last and where. Deleting it, or adding it to the shared context, which
/// every session then follows as the person's own.
// @project-doc docs/domains/20261123-project_memory.md#memory_review
package struct MemoryEditor: View {
    let store: AppStore
    let memory: MemoryStore
    let original: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var kind = "fact"
    @Local private var title = ""
    @Local private var hook = ""
    @Local private var text = ""
    @Local private var saving = false
    @Local private var showHistory = false

    package init(store: AppStore, memory: MemoryStore, original: JSON) {
        self.store = store
        self.memory = memory
        self.original = original
    }

    private var dirty: Bool {
        kind != original["kind"].str || title != original["title"].str || hook != original["hook"].str || text != original["body"].str
    }
    private var valid: Bool { ![title, hook, text].contains { $0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty } }

    package var body: some View {
        SheetLayout(title: L.text("团队记忆"), subtitle: MemoryText.source(original), scrolls: false) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Picker(L.text("类型"), selection: $kind) {
                        ForEach(memory.memories[original["team"].str]?["kinds"].array ?? [], id: \.self) { k in Text(k["label"].str).tag(k["id"].str) }
                    }
                    .labelsHidden().fixedSize()
                    TextField(L.text("标题"), text: $title).textFieldStyle(.roundedBorder)
                }
                TextField(L.text("一句话摘要：之后的任务检索到这条时先看到这一行"), text: $hook).textFieldStyle(.roundedBorder)
                TextArea(text: $text, minHeight: 200, label: L.text("正文"))
                ForEach(MemoryText.facts(original), id: \.self) { line in
                    Text(line).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                Text(L.text("这是 Agent 记下的记忆，之后的任务读到后会先核对再用。要团队必须遵守，加入共享资料。"))
                    .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        } footer: {
            SheetDelete(title: L.text("删除…")) {
                Task { if await memory.deleteMemory(original) { dismiss() } }
            }
            Button(L.text("历史版本…")) { showHistory = true }
                .help(L.text("这条记忆以前的版本，可以恢复其中一个"))
                .popover(isPresented: $showHistory, width: Popover.wide, arrowEdge: .top) {
                    MemoryHistory(store: store, memory: memory, entry: original) { showHistory = false; dismiss() }
                }
            Button(L.text("加入共享资料…")) { addToSharedContext() }
                .help(L.text("把这条记忆作为一行加进共享资料，保存后每个任务都按它来"))
            SheetActions(primary: L.text("保存"), dirty: dirty, busy: saving, disabled: !dirty || !valid,
                         help: valid ? "" : L.text("标题、摘要和正文都要写")) { save() }
        }
        .frame(minWidth: 560, idealWidth: 600, minHeight: 440, idealHeight: 500)
        .onAppear {
            kind = original["kind"].str
            title = original["title"].str
            hook = original["hook"].str
            text = original["body"].str
        }
    }

    private func save() {
        let body: JSON = ["kind": JSON(kind), "title": JSON(title), "hook": JSON(hook), "body": JSON(text)]
        $saving.run {
            if await memory.saveMemory(original, body) { dismiss() }
        }
    }

    /// Open the shared context in this sheet's place, with the memory added as a line (as the
    /// server writes it, `sharedContextLine`); it counts as unsaved there. Changes made here are saved first.
    private func addToSharedContext() {
        let teamId = original["team"].str
        guard let team = store.team(teamId) else { return }
        Task {
            if dirty {
                guard valid else { return }
                let body: JSON = ["kind": JSON(kind), "title": JSON(title), "hook": JSON(hook), "body": JSON(text)]
                guard await memory.saveMemory(original, body) else { return }
            }
            let line = memory.memoryList(of: teamId).first { $0["id"] == original["id"] }?["sharedContextLine"].str ?? original["sharedContextLine"].str
            await store.editSharedContext(team.json, adding: [line])
        }
    }
}

/// A consolidation's page: the team lead's one turn over the memories, with what it changed.
package struct ConsolidationView: View {
    let run: RecordModel
    let memory: MemoryStore

    package init(run: RecordModel, memory: MemoryStore) {
        self.run = run
        self.memory = memory
    }

    package var body: some View {
        let st = run.shown
        let me = run.who("lead")
        let info = st.session(.member("lead"))
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .center, spacing: 12) {
                Avatar(initials: me.initials, color: me.color, size: 34, employee: me.employee)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: st.page.title).font(.display(.title3))
                    Text(L.text("\(me.name) · \(run.runJSON["snapshot"]["team"]["name"].str)")).font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                Button(L.text("打开团队")) { run.store.open(.home(run.teamId)) }
                    .disabled(run.store.team(run.teamId) == nil)
            }
            // What the consolidation came to is the agent's words: it yields to the conversation as
            // the other parts beside a session do.
            if let done = st.consolidated["text"].string {
                Yielding { Note(text: done, tone: .green) }
            } else if let unfinished = st.page.unfinished {
                // The agent's words, when it failed with some, are the problem under the server's line.
                Yielding {
                    if let p = st.run.problem { ProblemNote(problem: p.within(unfinished), store: run.store) } else { Note(text: unfinished, tone: .amber) }
                }
            }
            ConsolidationChanges(memory: memory, run: run.id)
            SessionCard(run: run, st: st, title: me.name, info: info, target: .member("lead"))
                .frame(maxHeight: .infinity)
        }
        .padding(20)
        .frame(maxWidth: 980, maxHeight: .infinity, alignment: .topLeading)
        .frame(maxWidth: .infinity)
    }
}

/// The memories a consolidation took out that can still be brought back, under the team's memories.
struct TakenOutMemories: View {
    let memory: MemoryStore
    let team: String

    var body: some View {
        let rows = memory.memories[team]?["takenOut"].array ?? []
        VStack(alignment: .leading, spacing: 0) {
            ForEach(rows, id: \.self) { m in
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(m["title"].str).font(.callout).lineLimit(1)
                        Text(m["takenOut"].str).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                    }
                    Spacer(minLength: 6)
                    Button(L.text("恢复")) { Task { _ = await memory.restoreMemory(m["id"].str, team: team) } }
                        .help(m["keptUntil"].str)
                }
                .padding(.vertical, 5)
                if m != rows.last { Divider() }
            }
        }
        .padding(8)
        .background(Color.secondary.opacity(0.06), in: RoundedRectangle(cornerRadius: Radius.control))
    }
}

/// The versions of a memory, newest first, in a popover of its sheet: each with what ended it, and
/// a button that puts it back (`restored` then closes the sheet, whose fields hold the old text).
struct MemoryHistory: View {
    let store: AppStore
    let memory: MemoryStore
    let entry: JSON
    var restored: () -> Void = {}
    @Local private var history: Loadable<JSON> = .loading

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(L.text("历史版本")).font(.headline)
            LoadableView(state: history, style: .note, store: store, retry: { await load() }) { history in
                versions(history["versions"].array)
            }
        }
        .task { await load() }
    }

    private func load() async {
        if let read = await Loadable.read(L.text("读取历史版本失败"), { try await memory.memoryHistory(entry["id"].str) }) { history = read }
    }

    @ViewBuilder private func versions(_ versions: [JSON]) -> some View {
            if versions.isEmpty {
                Text(L.text("这条记忆还没有改过。")).font(.callout).foregroundStyle(.secondary)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(versions, id: \.self) { v in
                            VStack(alignment: .leading, spacing: 3) {
                                HStack(alignment: .firstTextBaseline) {
                                    Text(v["ended"].str).font(.caption).foregroundStyle(.secondary)
                                    Spacer(minLength: 8)
                                    Button(L.text("恢复这一版")) {
                                        Task {
                                            if await memory.restoreMemory(entry["id"].str, team: entry["team"].str, seq: v["seq"].int) { restored() }
                                        }
                                    }
                                }
                                Text(v["title"].str).font(.callout.weight(.medium))
                                Text(v["body"].str).font(.callout).foregroundStyle(.secondary).lineLimit(6)
                                Text(MemoryText.source(v)).font(.caption2).foregroundStyle(.secondary)
                            }
                            .padding(.vertical, 8)
                            if v != versions.last { Divider() }
                        }
                    }
                }
                .frame(maxHeight: 380)
            }
    }
}

/// What a consolidation changed, memory by memory, on its page: what it did and why, the memory before
/// and after when opened, and undoing the whole consolidation.
struct ConsolidationChanges: View {
    let memory: MemoryStore
    let run: String

    var body: some View {
        let view = memory.consolidationChanges[run] ?? .null
        let changes = view["changes"].array
        VStack(alignment: .leading, spacing: 8) {
            if !changes.isEmpty {
                HStack {
                    Text(L.text("改了的记忆")).font(.headline)
                    Text(verbatim: "\(changes.count)").font(.headline).foregroundStyle(.secondary)
                    Spacer()
                    if view["canUndo"].bool == true {
                        Button(L.text("撤销这次整理…")) { Task { await memory.undoConsolidation(run) } }
                            .help(L.text("改写的记忆回到整理之前，删掉的恢复；之后又改过的不动"))
                    }
                }
                if let undone = view["undone"].string { Note(text: undone) }
                // At its own height, so a short list leaves no gap above the conversation; a long one
                // scrolls in its share of the page.
                Yielding {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(changes, id: \.self) { c in
                            DisclosureGroup {
                                HStack(alignment: .top, spacing: 12) {
                                    side(L.text("之前"), c["before"])
                                    side(L.text("之后"), c["after"])
                                }
                                .padding(.vertical, 4)
                            } label: {
                                HStack(spacing: 6) {
                                    Pill(c["did"].str, MemoryText.didTone(c))
                                    Text(c["title"].str).font(.callout).lineLimit(1)
                                    if !c["reason"].str.isEmpty {
                                        Text(c["reason"].str).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                    }
                                    Spacer(minLength: 0)
                                    if !c["state"].str.isEmpty { Text(c["state"].str).font(.caption).foregroundStyle(Tone.amber.color) }
                                }
                            }
                            .padding(.vertical, 4)
                            if c != changes.last { Divider() }
                        }
                    }
                }
            }
        }
        .task { await memory.loadConsolidationChanges(run) }
    }

    /// One side of a change: the memory's title and body, or that there was none.
    private func side(_ name: String, _ m: JSON) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(name).font(.caption.weight(.medium)).foregroundStyle(.secondary)
            if m.isNull {
                Text(L.text("（没有）")).font(.callout).foregroundStyle(.secondary)
            } else {
                Text(m["title"].str).font(.callout.weight(.medium))
                Text(m["body"].str).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A switch of the team's own, beside what it changes (`aboutYou` on the 「关于你」 tile,
/// `readCommits` on the team memory): flipping it saves the team (`AppStore.setTeamSwitch`).
package struct TeamSwitch: View {
    let store: AppStore
    let team: Team
    let key: String
    let label: String

    package init(store: AppStore, team: Team, key: String, label: String) {
        self.store = store
        self.team = team
        self.key = key
        self.label = label
    }

    package var body: some View {
        Toggle(label, isOn: Binding(get: { team.json[key].truthy }, set: { on in
            Task { await store.setTeamSwitch(team.id, key, on) }
        }))
        .toggleStyle(.switch).controlSize(.small)
    }
}
