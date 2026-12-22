import JanusBase
import JanusDesign
import JanusPeople
import JanusSolos
import JanusState
import JanusWire
import SwiftUI

/// A project, all of it on one page: a line to start something from, what waits on the person and
/// everything done here, and beside it who watches it, what is remembered of it, and what everyone
/// working here is given.
// @project-doc docs/architecture/20261206-macos_screens.md#screens_project
struct ProjectView: View {
    let stores: AppStores
    let project: Project
    private var store: AppStore { stores.root }
    /// What the folder is, as the server says: its branch, or that it is not a repository.
    @Local private var folder: JSON?

    var body: some View {
        VStack(spacing: 6) {
            Bar { Text(project.name).font(.strong) } trail: {
                MoreMenu(label: L.text("项目操作")) { ProjectMenu(stores: stores, project: project) }
            }
            ScrollPage {
                Text(project.name).font(.display).lineLimit(1)
                HStack(spacing: 14) {
                    Text(L.tilde(project.path)).font(.mono).lineLimit(1).truncationMode(.middle).selectable()
                    if let b = folder?["branch"].string {
                        HStack(spacing: 4) { Image(systemName: "arrow.triangle.branch").font(.system(size: 11.5)); Text(b).font(.mono) }
                    } else if folder?["git"].bool == false {
                        Text(L.text("不是 Git 仓库"))
                    }
                    if folder?["exists"].bool == false { Text(L.text("文件夹不见了")).foregroundStyle(Color.del) }
                }
                .foregroundStyle(Color.dim).padding(.top, 6)
                quick.padding(.top, 20)
                AdaptiveColumns(side: 334, minMain: 460, spacing: 40) {
                    RecordsPart(store: store, list: "/api/records?project=\(API.q(project.id))", split: true)
                    aside
                }
                .padding(.top, 26)
            }
        }
        .task(id: project.path) { folder = await store.inspect(folder: project.path) }
    }

    /// Looks like the box to write in, and goes to it.
    private var quick: some View {
        let who = project.who
        return Button { store.open(.start(.project(project.id))) } label: {
            HStack(spacing: 10) {
                if let who { Faces(store.people(who), size: 22, most: 5) }
                Text(who == nil ? L.text("在 \(project.name) 里做点什么") : L.text("在 \(project.name) 里做点什么，默认交给 \(project.whoName)"))
                    .foregroundStyle(Color.faint).lineLimit(1)
                Spacer(minLength: 0)
                Image(systemName: "arrow.up").foregroundStyle(Color.faint)
            }
            .padding(.horizontal, 14).frame(minHeight: 48)
            .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
            .overlay(RoundedRectangle(cornerRadius: Radius.pane).strokeBorder(Color.line2))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain).hoverable(Radius.pane)
    }

    private var aside: some View {
        VStack(alignment: .leading, spacing: 26) {
            ProjectLoops(store: store, loops: stores.loops, project: project)
            ProjectMemories(store: store, memory: stores.memory, project: project)
            VStack(alignment: .leading, spacing: 6) {
                BlockTitle(L.text("共享资料")) {
                    Button(project.sharedContext.isEmpty ? L.text("写一份") : L.text("修改")) { Task { await store.editSharedContext(of: project.id) } }.buttonStyle(.textLink)
                }
                Text(project.sharedContext.isEmpty ? L.text("写给每个人看的背景：产品是什么、有哪些约定。") : project.sharedContext)
                    .foregroundStyle(Color.dim).lineLimit(6).fixedSize(horizontal: false, vertical: true)
            }
            if let auto = stores.steward.autoDispatches(project.id) {
                VStack(alignment: .leading, spacing: 6) {
                    BlockTitle(L.text("管家"))
                    Line {
                        TwoLines(L.text("派活不用我确认"), auto ? L.text("你对它说了要做的事，它直接派出") : L.text("它先写成草稿，你确认了才派出"))
                    } trail: {
                        Toggle(L.text("派活不用我确认"), isOn: Binding(get: { auto }, set: autoDispatch)).toggleStyle(.janus)
                    }
                }
            }
        }
    }

    /// Turn the project's switch for work that goes without asking: on only once the person read
    /// what that risks, off at once.
    // @project-doc docs/domains/20261206-steward_projects.md#auto_dispatch
    private func autoDispatch(_ on: Bool) {
        if on, !confirm(
            L.text("让管家在「\(project.name)」里直接派活？"),
            L.text("它可能听错、选错项目或人，也可能被邮件、网页里的话带偏，你还没看就开始做。\n\n做事的 Agent 会改这个项目的文件、运行命令，也会消耗额度。一个人做的，和不是 Git 仓库的，直接改项目文件夹；Git 仓库里团队做的先改副本，交付时没有遗留问题就自动合并。\n\n中途停下，已经做的不会撤回。"),
            ok: L.text("允许直接派出")
        ) { return }
        Task { await stores.steward.setAutoDispatch(project.id, on) }
    }
}

/// A project that was removed: what was done in it, to open or delete.
struct RemovedProjectView: View {
    let store: AppStore
    /// Its id.
    let project: String

    var body: some View {
        let name = store.sidebar.removed.first { $0.id == project }?.name ?? L.text("已移除的项目")
        VStack(spacing: 6) {
            Bar { Text(name).font(.strong) }
            ScrollPage(width: 760) {
                Text(name).font(.display)
                Text(L.text("这个项目已经移除，做过的事还在这里。文件夹没有动，想接着用就再新建一次。")).foregroundStyle(Color.dim).padding(.top, 6)
                RecordsPart(store: store, list: "/api/records?project=\(API.q(project))", split: false).padding(.top, 26)
            }
        }
    }
}

/// Every record of a list, read on at its end; with `split`, those that wait on the person first.
struct RecordsPart: View {
    let store: AppStore
    let split: Bool
    @Local private var pager: RecordPager

    init(store: AppStore, list: String, split: Bool) {
        self.store = store
        self.split = split
        _pager = Local(wrappedValue: RecordPager(list: list, api: store.api))
    }

    var body: some View {
        let waiting = split ? pager.records.filter { $0.waiting > 0 } : []
        let rest = split ? pager.records.filter { $0.waiting == 0 } : pager.records
        VStack(alignment: .leading, spacing: 0) {
            if !waiting.isEmpty {
                BlockTitle(L.text("等你"), waiting: waiting.count).padding(.bottom, 6)
                ForEach(waiting) { RecordLine(store: store, record: $0) }
            }
            if !rest.isEmpty {
                BlockTitle(waiting.isEmpty ? L.text("全部") : L.text("其他")).padding(.top, waiting.isEmpty ? 0 : 26).padding(.bottom, 6)
                LazyVStack(spacing: 0) { ForEach(rest) { RecordLine(store: store, record: $0) } }
            }
            if let problem = pager.problem {
                ProblemNote(problem: problem, store: store) { await pager.retry() }.padding(.top, 10)
            } else if pager.more {
                ProgressView().controlSize(.small).frame(maxWidth: .infinity).padding(.vertical, 12).onAppear { Task { await pager.loadMore() } }
            } else if pager.records.isEmpty, pager.loaded {
                Text(L.text("还没有内容。在上面写一句就能开始。")).foregroundStyle(Color.dim)
            }
        }
        // The sidebar is read again whenever a record changes: so is this.
        .task(id: store.listsReads) { await pager.refresh() }
    }
}
