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
struct ProjectView: View {
    let stores: AppStores
    let project: Project
    private var store: AppStore { stores.root }
    /// What the folder is, as the server says: its branch, or that it is not a repository.
    @Local private var folder: JSON?
    @Local private var talkId = UUID()

    var body: some View {
        VStack(spacing: 6) {
            Bar(menuLabel: L.text("项目操作")) { Text(project.name).font(.strong) } menu: { ProjectMenu(stores: stores, project: project) }
            ScrollPage {
                Text(project.name).font(.display).lineLimit(1)
                HStack(spacing: 14) {
                    Text(L.tilde(project.path)).font(.mono).lineLimit(1).truncationMode(.middle).selectable()
                    if let b = folder?["branch"].string {
                        HStack(spacing: 4) { Image(systemName: "arrow.triangle.branch").font(.icon(.small)); Text(b).font(.mono) }
                    } else if folder?["git"].bool == false {
                        Text(L.text("不是 Git 仓库"))
                    }
                    if folder?["exists"].bool == false { Text(L.text("文件夹不见了")).foregroundStyle(Color.del) }
                }
                .foregroundStyle(Color.dim).padding(.top, 6)
                HStack(spacing: 8) {
                    quick
                    if let projectHub = store.projectHub { talk(to: projectHub) }
                }
                .padding(.top, 20)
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
        Button { store.open(.start(.project(project.id))) } label: {
            HStack(spacing: 10) {
                if let agent = project.agent { Face(store.person(.agent(agent)), size: 22) }
                Text(project.agent == nil ? L.text("在 \(project.name) 里做点什么") : L.text("在 \(project.name) 里做点什么，默认交给 \(project.whoName)"))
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

    /// Beside it, straight to a chat with 项目主控.
    private func talk(to projectHub: ProjectHub) -> some View {
        let person = store.person(.employee(projectHub.employee))
        let act = { store.startsWork?.prepare(projectHub, in: project.id) ?? () }
        return Button(action: act) {
            HStack(spacing: 8) {
                Face(person, size: 22)
                Text(person.name).lineLimit(1).frame(maxWidth: 140).fixedSize()
            }
            .padding(.horizontal, 14).frame(minHeight: 48)
            .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
            .overlay(RoundedRectangle(cornerRadius: Radius.pane).strokeBorder(Color.line2))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain).hoverable(Radius.pane)
        .help(projectHub.line)
        .accessibilityLabel(projectHub.talk)
        .probedButton(projectHub.talk, id: talkId, action: act)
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
                        TwoLines(L.text("让管家直接开工"), L.text("打开：你让它做的事马上开始。关着：先给你看草稿，你点「派出」才开始。"))
                    } trail: {
                        Toggle(L.text("让管家直接开工"), isOn: Binding(get: { auto }, set: autoDispatch)).toggleStyle(.janus)
                    }
                }
            }
        }
    }

    /// Turn the project's switch for work the steward starts directly: on only once the person read
    /// what that risks, off at once.
    private func autoDispatch(_ on: Bool) {
        if on, !confirm(
            L.text("让管家在「\(project.name)」里直接开工？"),
            L.text("它可能听错、选错项目或人，也可能被邮件、网页里的话带偏，你还没看就开始做。\n\n做事的 Agent 会改这个项目的文件、运行命令，也会消耗额度。不是 Git 仓库的，直接改项目文件夹；Git 仓库里没有没提交的内容、也没有别的活在直接改时直接改，否则先改副本。团队做的交付时没有遗留问题就自动提交或合并，一个人做的等你说了才提交或合并。\n\n中途停下，已经做的不会撤回。"),
            ok: L.text("允许直接开工")
        ) { return }
        Task { await stores.steward.setAutoDispatch(project.id, on) }
    }
}

/// The page of a project that is not there: deleted since, or removed long ago.
struct GoneProjectView: View {
    var body: some View {
        VStack(spacing: 6) {
            Bar { Text(L.text("项目不在了")).font(.strong) }
            ScrollPage(width: 760) {
                Text(L.text("项目不在了")).font(.display)
                Text(L.text("它已经从 Janus 里删除，项目文件夹没有动。想接着用，就用这个文件夹再新建一个项目。")).foregroundStyle(Color.dim).padding(.top, 6)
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
            }
            LazyVStack(spacing: 0) {
                ForEach(rest) { RecordLine(store: store, record: $0) }
                // Lazy with the rows: it reads on once it is scrolled to, not all pages at once.
                if pager.more, pager.problem == nil { MoreRecords(pager: pager).padding(.vertical, 12) }
            }
            if let problem = pager.problem {
                ProblemNote(problem: problem, store: store) { await pager.retry() }.padding(.top, 10)
            } else if pager.records.isEmpty, pager.loaded {
                Text(L.text("还没有内容。在上面写一句就能开始。")).foregroundStyle(Color.dim)
            }
        }
        // The sidebar is read again whenever a record changes: so is this.
        .task(id: store.listsReads) { await pager.refresh() }
    }
}
