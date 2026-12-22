import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// A project's memory: who tidies it and from what, and every memory, to search, change, add to the
/// shared context or delete; under them the ones a consolidation took out, to bring back.
// @project-doc docs/architecture/20261206-macos_screens.md#project_memory
package struct MemoryView: View {
    let store: AppStore
    let memory: MemoryStore
    let project: Project

    package init(store: AppStore, memory: MemoryStore, project: Project) {
        self.store = store
        self.memory = memory
        self.project = project
    }

    package var body: some View {
        let view = memory.memories[project.id]
        VStack(spacing: 6) {
            Bar {
                Crumb(project.name) { store.open(.project(project.id)) }
                Text(L.text("项目记忆")).font(.strong)
            } trail: {
                if let view, view["consolidation"]["running"].string == nil {
                    let can = view["consolidation"]["canStart"].truthy
                    AsyncButton(L.text("现在整理")) { await memory.consolidate(project.id) }
                        .controlSize(.small)
                        .disabled(!can)
                        .help(can ? L.text("补上漏记的，合并重复的，改正过时的，删掉没用的") : L.text("上次整理以来没有新的事可以整理"))
                }
            }
            ScrollPage(width: 820) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(L.text("项目记忆")).font(.display).accessibilityAddTraits(.isHeader)
                    HowItWorks(title: L.text("项目记忆"), lines: Self.how)
                }
                Text(L.text("在这里做事时记下来的事。谁来做，要用时都查得到。")).foregroundStyle(Color.dim).padding(.top, 8)
                    .fixedSize(horizontal: false, vertical: true)
                if let view {
                    MemoryTidying(store: store, memory: memory, project: project, consolidation: view["consolidation"]).padding(.top, 18)
                    MemoryList(store: store, memory: memory, view: view).padding(.top, 22)
                }
            }
        }
        .task(id: project.id) { await memory.loadMemories(project.id) }
        .onDisappear { memory.filter = MemoryFilter() }
    }

    private static var how: [String] {
        [
            L.text("在这个项目里做事的人记下以后还用得上的事：怎么跑测试、踩过的坑、为什么这样做、你提过的要求。每条写着谁在哪件事里记的，依据哪些文件。"),
            L.text("它不会塞进每次开工的说明里。做事的人要用时按关键词查，用之前先核对；和共享资料冲突时，以共享资料为准。"),
            L.text("依据的文件变了或没了、很久没人用过的，标成需要核对，下次整理时先看它们。"),
            L.text("做完 5 个任务、离上次又过了一天，就自动整理一次。整理改了什么可以逐条看、整次撤销，删掉的 30 天内能恢复。"),
            L.text("从提交记录里学时，只读每次提交的说明、日期和改了哪些文件，不读代码改动和作者。"),
        ]
    }
}

/// How the memory is kept in order: who does it, whether from the commits too, and the consolidation
/// at work or the last one.
private struct MemoryTidying: View {
    let store: AppStore
    let memory: MemoryStore
    let project: Project
    let consolidation: JSON
    @Local private var picking = false

    var body: some View {
        VStack(spacing: 0) {
            Line { TwoLines(L.text("由谁整理"), L.text("隔一阵把重复的合并、过时的改掉")) } trail: { keeper }
            if consolidation["repository"].truthy {
                Line { TwoLines(L.text("从提交记录里学"), L.text("整理时也读这个仓库新的提交")) } trail: {
                    Toggle(L.text("从提交记录里学"), isOn: Binding { project.readCommits } set: { on in
                        Task { await store.change(project: project.id) { $0["readCommits"] = JSON(on) } }
                    })
                }
            }
            if let running = consolidation["running"].string {
                Line { TwoLines(L.text("正在整理"), L.text("好了会出现在收件箱里")) } trail: {
                    Button(L.text("打开看看")) { store.open(.solo(running)) }.buttonStyle(.line).controlSize(.small)
                }
            } else if let last = consolidation["last"]["solo"].string {
                Line { TwoLines(L.text("上次整理"), L.dateTime(consolidation["last"]["at"].double ?? 0)) } trail: {
                    Button(L.text("看改了什么")) { store.open(.solo(last)) }.buttonStyle(.line).controlSize(.small)
                        .help(L.text("逐条看，也能整次撤销"))
                }
            }
            Color.line.frame(height: 1)
        }
    }

    private var keeper: some View {
        let who = project.keeper.map(Who.one)
        let usual = (title: L.text("跟着默认交给的人"), detail: L.text("团队时是负责人"))
        return Button { picking.toggle() } label: {
            HStack(spacing: 6) {
                if let one = project.keeper { Face(store.person(one), size: 18) }
                Text(who.map(store.name) ?? usual.title)
                Image(systemName: "chevron.down").font(.system(size: 8.5, weight: .semibold)).opacity(0.8)
            }
        }
        .buttonStyle(.option)
        .accessibilityLabel(L.text("由谁整理"))
        .accessibilityValue(who.map(store.name) ?? usual.title)
        .picker(isPresented: $picking, width: 330) {
            WhoList(store: store, who: who, teams: false, none: (usual.title, usual.detail, { keep(nil) })) { keep($0.one) }
        }
    }

    private func keep(_ one: One?) {
        picking = false
        Task { await store.change(project: project.id) { $0["keeper"] = one?.json ?? .null } }
    }
}

/// The memories, by kind and by words, and the ones a consolidation took out.
private struct MemoryList: View {
    let store: AppStore
    let memory: MemoryStore
    /// The project's memory as the server sent it.
    let view: JSON

    var body: some View {
        let all = view["memories"].array, taken = view["takenOut"].array
        let listed = memory.filter.listed(all)
        VStack(alignment: .leading, spacing: 0) {
            if all.isEmpty {
                Text(L.text("还没有记忆。做事时记下的，和整理时从做完的任务里补上的，会出现在这里。")).foregroundStyle(Color.dim)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                FlowLayout(spacing: 10) {
                    Segmented(parts(all), selection: Bindable(memory).filter.part, label: L.text("看哪一类")) { title($0, of: all) }
                    TextField(L.text("找记忆"), text: Bindable(memory).filter.query).field().frame(width: 180).accessibilityLabel(L.text("找记忆"))
                }
                .padding(.bottom, 8)
                ForEach(listed, id: \.self) { MemoryRow(store: store, memory: memory, entry: $0) }
                if listed.isEmpty { Text(L.text("没有这样的记忆。")).foregroundStyle(Color.dim).padding(.vertical, 14) }
            }
            if !taken.isEmpty {
                BlockTitle(L.text("整理删掉的")).padding(.top, 26)
                Text(L.text("留 30 天，之后找不回来。")).font(.note).foregroundStyle(Color.faint).padding(.bottom, 6)
                ForEach(taken, id: \.self) { m in
                    Line { TwoLines(m["title"].str, m["takenOut"].str).foregroundStyle(Color.dim) } trail: {
                        Button(L.text("恢复")) { Task { _ = await memory.restoreMemory(m) } }.buttonStyle(.textLink).help(m["keptUntil"].str)
                    }
                }
            }
        }
    }

    /// The kinds there are, as the server lists them; the ones to check only while there are any.
    private func parts(_ all: [JSON]) -> [MemoryFilter.Part] {
        let check: [MemoryFilter.Part] = all.contains(where: MemoryText.needsAttention) || memory.filter.part == .attention ? [.attention] : []
        return [.all] + view["kinds"].array.map { .kind($0["id"].str) } + check
    }

    private func title(_ part: MemoryFilter.Part, of all: [JSON]) -> String {
        switch part {
        case .all: L.text("全部 \(all.count)")
        case .attention: L.text("需要核对 \(all.filter(MemoryText.needsAttention).count)")
        case .kind(let id): view["kinds"].array.first { $0["id"].str == id }?["label"].str ?? id
        }
    }
}

/// One memory: its kind, what it says, where it comes from, and what can be done to it.
private struct MemoryRow: View {
    let store: AppStore
    let memory: MemoryStore
    let entry: JSON

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Tag(entry["kindLabel"].str)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(entry["title"].str).fixedSize(horizontal: false, vertical: true)
                    if MemoryText.needsAttention(entry) { Tag(entry["attentionLabel"].str) }
                }
                Text(entry["hook"].str).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                source.font(.note).foregroundStyle(Color.faint).lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 12) {
                Button(L.text("修改")) { memory.editingMemory = entry }
                Button(L.text("加进共享资料")) { Task { await memory.addToSharedContext(entry) } }
                    .help(L.text("作为一行加进共享资料，保存后每个人做事都按它来"))
                Button(L.text("删除")) { Task { _ = await memory.deleteMemory(entry) } }
            }
            .buttonStyle(.textLink).foregroundStyle(Color.dim).fixedSize()
        }
        .padding(.horizontal, 8).padding(.vertical, 10)
        .overlay(alignment: .top) { Color.line.frame(height: 1) }
        .help(([MemoryText.source(entry)] + MemoryText.facts(entry)).joined(separator: "\n"))
    }

    /// How sure it is, the piece of work it was written in, to open, and the files it rests on.
    private var source: some View {
        HStack(alignment: .firstTextBaseline, spacing: 0) {
            if let record = entry["recordId"].string, let owner = entry["recordOwner"].string, let title = entry["recordTitle"].string {
                Text(L.text("\(entry["basisLabel"].str)，来自")).fixedSize()
                Button(title) { store.open(.record(record, Owner(owner))) }.buttonStyle(.textLink)
            } else {
                Text(L.text("\(entry["basisLabel"].str)，\(entry["source"].str)"))
            }
            if let files { (Text(L.text("，")) + Text(verbatim: files).font(.mono(12))).truncationMode(.middle) }
        }
    }

    private var files: String? {
        let paths = entry["refs"].array.map { $0["path"].str }
        return paths.isEmpty ? nil : paths.joined(separator: "  ")
    }
}

/// A project's memory as a part of its page: the last few, and the way to them all.
// @project-doc docs/architecture/20261206-macos_screens.md#project_memory
package struct ProjectMemories: View {
    let store: AppStore
    let memory: MemoryStore
    let project: Project

    static let shown = 3

    package init(store: AppStore, memory: MemoryStore, project: Project) {
        self.store = store
        self.memory = memory
        self.project = project
    }

    package var body: some View {
        let list = memory.memoryList(of: project.id)
        VStack(alignment: .leading, spacing: 0) {
            BlockTitle(L.text("项目记忆")) {
                Button(list.isEmpty ? L.text("打开") : L.text("全部 \(list.count) 条")) { store.open(.memory(project.id)) }.buttonStyle(.textLink)
            }
            .padding(.bottom, 6)
            if list.isEmpty {
                Text(L.text("在这里做事时记下来的事实、决定和坑。谁来做，要用时都查得到。")).foregroundStyle(Color.dim)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ForEach(list.prefix(Self.shown), id: \.self) { m in
                Line { Tag(m["kindLabel"].str) } content: {
                    Text(m["title"].str).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .task(id: project.id) { await memory.loadMemories(project.id) }
    }
}
