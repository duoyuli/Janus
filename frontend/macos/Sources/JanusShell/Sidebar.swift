import Foundation
import JanusBase
import JanusDesign
import JanusPeople
import JanusPlatform
import JanusSettings
import JanusState
import JanusWire
import Observation
import SwiftUI

/// How the person keeps the sidebar on this Mac: open or not, how wide, grouped by project or by state,
/// which groups are folded, and which list everything that was done in them.
@Observable @MainActor
package final class SidebarModel: StreamListener {
    package enum Grouping: String { case project, state }

    /// A group whose records can all be listed.
    package enum Whole: Hashable {
        case project(String), loose, leftovers
        /// What this conversation handed out.
        case under(String)

        var list: String {
            switch self {
            case .project(let id): "/api/records?project=\(API.q(id))"
            case .loose: "/api/records?loose=1"
            case .leftovers: "/api/records?leftovers=1"
            case .under(let id): "/api/records?chat=\(API.q(id))"
            }
        }
    }

    package var open = !UserDefaults.janus.bool(forKey: "janus.sidebarClosed") {
        didSet { UserDefaults.janus.set(!open, forKey: "janus.sidebarClosed") }
    }
    /// How wide the person made it; `shownWidth` is what the window leaves room for.
    package var width = (UserDefaults.janus.object(forKey: "janus.sidebarWidth") as? Double).map { SidebarModel.widths.clamp(CGFloat($0)) } ?? SidebarModel.usualWidth {
        didSet { UserDefaults.janus.set(Double(width), forKey: "janus.sidebarWidth") }
    }
    /// How wide the window is.
    var window: CGFloat = .infinity
    package var shownWidth: CGFloat { min(width, max(Self.widths.lowerBound, window - Self.pageLeast)) }

    package static let usualWidth: CGFloat = 268
    package static let widths: ClosedRange<CGFloat> = 220...560
    /// What the page beside it keeps, however wide the sidebar was made.
    package static let pageLeast: CGFloat = 640

    /// The person drags its edge to `width`: never past what the window leaves room for, so the
    /// edge comes back with the pointer.
    package func resize(to width: CGFloat) {
        self.width = Self.widths.clamp(min(width, window - Self.pageLeast))
    }

    package var grouping = Grouping(rawValue: UserDefaults.janus.string(forKey: "janus.sidebarGrouping") ?? "") ?? .project {
        didSet { UserDefaults.janus.set(grouping.rawValue, forKey: "janus.sidebarGrouping") }
    }
    package private(set) var folded = Set(UserDefaults.janus.stringArray(forKey: "janus.sidebarFolded") ?? []) {
        didSet { UserDefaults.janus.set(folded.sorted(), forKey: "janus.sidebarFolded") }
    }
    /// Whether what projects removed long ago left is unfolded: nobody looks for it, so it starts folded.
    package var leftoversOpen = UserDefaults.janus.bool(forKey: "janus.sidebarLeftovers") {
        didSet { UserDefaults.janus.set(leftoversOpen, forKey: "janus.sidebarLeftovers") }
    }
    /// The conversations whose work handed out is listed under them: folded until opened, a line each is enough.
    package private(set) var unfolded = Set(UserDefaults.janus.stringArray(forKey: "janus.sidebarUnder") ?? []) {
        didSet { UserDefaults.janus.set(unfolded.sorted(), forKey: "janus.sidebarUnder") }
    }
    /// What the groups asked to list everything have read, a page at a time.
    package private(set) var whole: [Whole: RecordPager] = [:]
    private let api: API

    // MARK: The order of the projects (`ProjectDrag.swift`)

    let store: AppStore
    var press = Press.none
    /// The project that was just moved, for the list to scroll to.
    var shownProject: String?
    /// Where each project's name is, from the start of the list's room, while it is built.
    @ObservationIgnored package internal(set) var heads: [String: CGRect] = [:]
    /// The window's own, for 「撤销」 in the menu bar.
    @ObservationIgnored package weak var undo: UndoManager?

    init(store: AppStore) { (self.store, api) = (store, store.api) }

    package func fold(_ id: String) {
        if folded.contains(id) { folded.remove(id) } else { folded.insert(id) }
    }

    package func unfold(_ id: String) {
        // Opened again, it starts with the latest.
        whole[.under(id)] = nil
        if unfolded.contains(id) { unfolded.remove(id) } else { unfolded.insert(id) }
    }

    /// List everything done in `group`; what the server listed of it stays until that is read.
    package func showAll(_ group: Whole) async {
        guard whole[group] == nil else { return }
        let pager = RecordPager(list: group.list, api: api)
        whole[group] = pager
        await pager.refresh()
    }

    /// What `group` lists: everything once that is read, else what the server `listed` of it.
    func shown(_ group: Whole, listed: [RecordRow]) -> [RecordRow] {
        if let pager = whole[group], pager.loaded { pager.records } else { listed }
    }

    package func heard(_ notices: [StreamNotice]) async {}
    package func readAll() async {}
    package func listsRead() async {
        for (group, pager) in whole {
            await pager.refresh()
            // The conversation is gone, or all it handed out is.
            if case .under = group, pager.loaded, pager.records.isEmpty, whole[group] === pager { whole[group] = nil }
        }
    }
}

/// The left of the window: where to start something, what waits, the steward, then the projects
/// with what was last done in each, as the server lays them out (`GET /api/sidebar`).
struct Sidebar: View {
    let stores: AppStores
    private var store: AppStore { stores.root }
    private var model: SidebarModel { stores.sidebar }
    @Environment(\.undoManager) private var undo
    @GestureState private var pressed = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            // The window's own buttons are drawn over the start of this row.
            HStack {
                Spacer()
                IconButton(symbol: "sidebar.left", label: L.text("收起侧栏"), color: .faint) { model.open = false }
            }
            .frame(height: 34).contentShape(Rectangle()).gesture(WindowDragGesture())
            .padding(.bottom, 8)
            entries
            list
            SidebarNotices(stores: stores)
            if let list = store.sidebar.getStarted, !store.onFirstPage { GetStartedCard(store: store, list: list) }
            SidebarRow(title: L.text("设置"), help: L.text("设置（⌘,）"), action: { store.openSettings(store.settingsTab) }) {
                Image(systemName: "gearshape").font(.icon(.large))
            } trail: {
                Text(store.serviceLostAt == nil ? L.text("服务已连接") : L.text("服务没有应答"))
                    .help(L.text("Janus 服务地址：\(store.serviceURL.host ?? ""):\(String(store.serviceURL.port ?? 80))"))
            }
            .padding(.top, 6)
        }
        .padding(8)
        .frame(width: model.shownWidth)
        .frame(maxHeight: .infinity, alignment: .top)
        .overlay(alignment: .trailing) { SidebarEdge(model: model) }
    }

    /// The name of the space the list's rows and a drag through them are measured in.
    nonisolated static let list = "sidebar.list"

    private var list: some View {
        GeometryReader { room in
            ScrollViewReader { scroll in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        switch model.grouping {
                        case .project: byProject
                        case .state: byState
                        }
                        if let left = store.sidebar.leftovers { leftovers(left) }
                    }
                    .padding(.bottom, 10)
                }
                .scrollIndicators(.never)
                .onChange(of: model.shownProject) {
                    guard let id = model.shownProject else { return }
                    model.shownProject = nil
                    scroll.scrollTo(ProjectHead.Place(id: id))
                }
            }
            // It stays as it is under the names, to come back to.
            .opacity(model.drag == nil ? 1 : 0)
            .overlay { if let drag = model.drag { DraggedProjects(drag: drag, projects: store.sidebar.projects) } }
            .coordinateSpace(.named(Self.list))
            // On the room and not on a row, which the list may take apart while it is dragged.
            .simultaneousGesture(DragGesture(minimumDistance: ProjectDrag.threshold, coordinateSpace: .named(Self.list))
                .updating($pressed) { _, pressed, _ in pressed = true }
                .onChanged { model.pointer(from: $0.startLocation, at: $0.location, height: room.size.height) }
                .onEnded { _ in model.letGo() })
        }
        .probedPage(.list)
        .onChange(of: pressed) { if !pressed { model.pressEnded() } }
        .onChange(of: model.grouping) { if model.drag != nil { model.dropDrag() } }
        .onChange(of: store.sidebar.projects.map(\.id)) { _, ids in if let drag = model.drag, !ids.contains(drag.id) { model.dropDrag() } }
        .onChange(of: undo, initial: true) { model.undo = undo }
        .onChange(of: store.showingSettings || model.grouping == .state) { _, hidden in if hidden { model.forgetMoves() } }
        .onDisappear { model.forgetMoves() }
    }

    @ViewBuilder private var entries: some View {
        let steward = stores.steward
        SidebarRow(title: L.text("新建"), selected: store.screen == .start(.anywhere), help: L.text("说一件要做的事（⌘N）"), action: { store.open(.start(.anywhere)) }) {
            Image(systemName: "plus").font(.icon(.large))
        }
        SidebarRow(title: L.text("收件箱"), selected: store.screen == .inbox, waiting: store.inbox.pending.count, action: { store.open(.inbox) }) {
            Image(systemName: "tray").font(.icon(.large))
        }
        SidebarRow(title: steward.stewardName, selected: store.screen == .steward, waiting: steward.view?["waiting"].int ?? 0, action: { store.open(.steward) }) {
            StewardMark(working: steward.view?["working"].string != nil)
        }
        .task { if !steward.read.asked { await steward.loadSteward() } }
        SidebarHead(title: model.grouping == .project ? L.text("项目") : L.text("按状态")) {
            IconButton(symbol: "line.3.horizontal.decrease", label: model.grouping == .project ? L.text("改为按状态分组") : L.text("改为按项目分组"), color: .faint) {
                model.grouping = model.grouping == .project ? .state : .project
            }
            IconButton(symbol: "plus", label: L.text("新建项目"), color: .faint) { store.show(.newProject) }
        }
    }

    // MARK: By project

    @ViewBuilder private var byProject: some View {
        let side = store.sidebar
        if side.projects.isEmpty && side.cloning.isEmpty {
            Text(L.text("还没有项目。")).foregroundStyle(Color.faint).padding(.horizontal, 8).padding(.vertical, 4)
        }
        ForEach(side.cloning) { CloningRow(store: store, clone: $0) }
        ForEach(side.projects) { p in
            ProjectHead(stores: stores, group: p, folded: model.folded.contains(p.id)).id(ProjectHead.Place(id: p.id))
            if !model.folded.contains(p.id) { inside(p) }
        }
        SidebarHead(title: L.text("临时对话")) {
            IconButton(symbol: "plus", label: L.text("新建临时对话"), color: .faint) { store.open(.start(.loose)) }
        }
        rows(side.loose, more: side.looseMore, all: .loose)
    }

    // MARK: Leftovers

    /// What is left of projects removed before removing one deleted it, under a line of its own at
    /// the very end, whichever way the rest is grouped.
    @ViewBuilder private func leftovers(_ left: SidebarView.Group) -> some View {
        Rectangle().fill(Color.line).frame(height: 1).padding(.horizontal, 8).padding(.top, 18)
        LeftoversHead(model: model, waiting: left.waiting) { Task { await store.deleteLeftovers() } }
        if model.leftoversOpen {
            Text(L.text("以前移除项目时，做过的事会留下来。不需要了可以全部删除。")).font(.note).foregroundStyle(Color.faint)
                .fixedSize(horizontal: false, vertical: true).padding(.horizontal, 8).padding(.bottom, 4)
            rows(left.records, more: left.more, all: .leftovers, project: true)
        }
    }

    @ViewBuilder private func inside(_ p: SidebarView.Group) -> some View {
        if let l = p.loops {
            SidebarRow(title: L.text("值班"), selected: store.screen == .loops(p.id), waiting: l.waiting, place: .inside, action: { store.open(.loops(p.id)) }) {
                Image(systemName: "clock").font(.icon(.regular))
            } trail: {
                Text(l.line)
            }
        }
        if p.records.isEmpty && p.more == 0 {
            SidebarRow(title: L.text("还没有内容，从这里开始"), faint: true, place: .inside, action: { store.open(.start(.project(p.id))) }) { EmptyView() }
        }
        rows(p.records, more: p.more, all: .project(p.id), inside: true)
    }

    /// The records of a group: those the server lists, or every one once asked for, read on at the
    /// end; `inside` a project's, set in under its name.
    @ViewBuilder private func rows(_ listed: [RecordRow], more: Int, all: SidebarModel.Whole, inside: Bool = false, project: Bool = false) -> some View {
        let pager = model.whole[all]
        ForEach(model.shown(all, listed: listed)) { withUnder($0, project: project, inside: inside) }
        if let pager, let problem = pager.problem {
            ProblemNote(problem: problem, store: store) { await pager.retry() }.padding(.vertical, 6)
        } else if let pager, pager.loaded {
            if pager.more { MoreRecords(pager: pager).padding(.vertical, 6) }
        } else if more > 0 {
            SidebarRow(title: L.text("更早的 \(more) 个"), faint: true, place: inside ? .inside : .edge, action: { Task { await model.showAll(all) } }) { EmptyView() }
        }
    }

    /// The work `r` handed out, hung on a line that ends at the last of what is there: those the server lists, or every one once asked for.
    @ViewBuilder private func handedOut(by r: RecordRow, _ under: RecordRow.Under) -> some View {
        let all = SidebarModel.Whole.under(r.id), pager = model.whole[all], shown = model.shown(all, listed: under.records)
        let goesOn = pager?.problem == nil && (pager?.loaded == true ? pager?.more == true : under.more > 0)
        ForEach(shown) { row($0, place: .under(last: !goesOn && $0.id == shown.last?.id)) }
        if let pager, let problem = pager.problem {
            ProblemNote(problem: problem, store: store) { await pager.retry() }.padding(.leading, SidebarPlace.under(last: true).outer).padding(.vertical, 6)
        } else if let pager, pager.loaded {
            if pager.more { MoreRecords(pager: pager).frame(height: SidebarPlace.under(last: true).height).hung(.under(last: true)) }
        } else if under.more > 0 {
            UnderRest(more: under.more) { Task { await model.showAll(all) } }
        }
    }

    /// A record, and the work it handed out under it once unfolded, hung on a line from its mark. Folded,
    /// its own row is lit for a page in there.
    @ViewBuilder private func withUnder(_ r: RecordRow, project: Bool, inside: Bool) -> some View {
        if inside, let under = r.under {
            let open = model.unfolded.contains(r.id)
            row(r, place: .inside, open: open, holds: !open && under.records.contains { $0.id == store.shownRun })
            if open { handedOut(by: r, under) }
        } else {
            row(r, project: project, place: inside ? .inside : .edge)
        }
    }

    // MARK: By state

    @ViewBuilder private var byState: some View {
        ForEach(store.sidebar.byState) { g in
            SidebarHead(title: g.name) {}
            ForEach(g.records) { row($0, project: true) }
            if g.more > 0 {
                Text(L.text("更早的在各个项目里")).font(.note).foregroundStyle(Color.faint).padding(.leading, 34).padding(.vertical, 5)
            }
        }
    }

    /// `open`: the work it handed out is listed under it; otherwise what waits on the person in there is said
    /// at its end, unless it waits itself. `holds`: the page shown is folded away under it.
    @ViewBuilder private func row(_ r: RecordRow, project: Bool = false, place: SidebarPlace = .edge, open: Bool = false, holds: Bool = false) -> some View {
        if store.renaming == .init(r.id, in: .sidebar) {
            // The mark and the words stay where they were: the box opens round the words.
            HStack(spacing: 1) {
                PeopleDots(r.people, pace: r.pace).frame(width: 16)
                RenameField(title: r.title, in: .sidebar, commit: { t in Task { await store.rename(r.id, owner: r.owner, to: t) } }, cancel: { store.renaming = nil })
            }
            .padding(.leading, 9 + place.inner).hung(place)
        } else {
            let selected = store.shownRun == r.id || holds
            let below = open || r.waiting > 0 ? "" : r.under?.label ?? ""
            let waits = r.waiting > 0 || !below.isEmpty
            let end = Text(verbatim: below.isEmpty ? r.time : below).fontWeight(waits ? .semibold : .regular).foregroundStyle(waits ? Color.you : .faint(on: selected))
            let under = place == .inside ? r.under.map { Tag(L.text("\($0.records.count + $0.more) 件"), open: open) } : nil
            SidebarRow(title: r.title, selected: selected, bright: waits || r.atWork,
                       help: [r.inCopy?.hint ?? r.title, project ? r.projectName ?? "" : "", r.people.map(\.name).joined(separator: L.text("、")), r.label.0].filter { !$0.isEmpty }.joined(separator: "\n"),
                       place: place, action: { store.open(.record(r.id, r.owner)) }) {
                PeopleDots(r.people, pace: r.pace)
            } trail: {
                HStack(spacing: 8) {
                    // What was handed out is in a copy as a rule, and is brought back by who handed it out.
                    if !place.isUnder, let copy = r.inCopy {
                        HStack(spacing: 3) {
                            Image(systemName: "square.on.square").font(.icon(.small)).accessibilityHidden(true)
                            Text(verbatim: "\(copy.files)").accessibilityLabel(L.text("\(copy.files) 个文件还在副本里"))
                        }
                    }
                    // Its room. A button in a button is not one to VoiceOver, so it lies over the row, below.
                    under.hidden()
                    end
                }
            }
            .overlay(alignment: .trailing) {
                if let under { HStack(spacing: 8) { UnderFold(title: r.title, count: under) { model.unfold(r.id) }; end.hidden() }.font(.fine).lineLimit(1).fixedSize().padding(.trailing, 8) }
            }
            .contextMenu { RecordMenu(store: store, record: r, list: .sidebar) }
        }
    }
}

extension RecordRow {
    /// How its people's mark moves.
    var pace: PeopleDots.Pace { atWork ? .working : waiting > 0 ? .waiting : .quiet }
}

/// How many things a record handed out, at the end of its row (`count`), to click: folds and opens them.
private struct UnderFold: View {
    let title: String
    let count: Tag
    let toggle: () -> Void
    @Local private var id = UUID()

    var body: some View {
        let label = count.open == true ? L.text("收起派出的活") : L.text("展开派出的活")
        Button(action: toggle) {
            count.hoverable(Radius.chip).frame(height: 32).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(label)
        .accessibilityLabel(L.text("\(label)「\(title)」"))
        .probedButton(L.text("\(label)「\(title)」"), id: id, action: toggle)
    }
}

/// The end of the work listed under who handed it out, while more is not: a click lists that here too.
private struct UnderRest: View {
    let more: Int
    let list: () -> Void
    @Local private var id = UUID()

    var body: some View {
        let title = L.text("还有 \(more) 件")
        SidebarRow(title: title, faint: true, help: L.text("在这里列出其余的"), place: .under(last: true), action: list) { EmptyView() }
            .probedButton(title, id: id, action: list)
    }
}

/// The steward's mark: a gate with its seam, the app's own; it blinks while the steward works.
private struct StewardMark: View {
    let working: Bool

    var body: some View {
        Image(nsImage: MenuBarMark.image).resizable().frame(width: 15, height: 15)
            .overlay(alignment: .topTrailing) {
                if working { Blink(color: .ink).frame(width: 5, height: 5).clipShape(Circle()).offset(x: 3, y: -2) }
            }
    }
}

/// The sidebar's edge: dragged, it makes the sidebar wider or narrower; a double click puts back
/// its usual width.
private struct SidebarEdge: View {
    let model: SidebarModel
    /// How wide the sidebar was when it was pressed.
    @Local private var from: CGFloat = 0

    var body: some View {
        DragEdge(begin: { from = model.shownWidth }, drag: { model.resize(to: from + $0) }, reset: { model.width = SidebarModel.usualWidth })
            .frame(width: 8)
            .help(L.text("拖动调整侧栏宽度，双击恢复默认"))
            .accessibilityElement()
            .accessibilityLabel(L.text("侧栏宽度"))
            .accessibilityValue(Text(verbatim: "\(Int(model.shownWidth))"))
            .accessibilityAdjustableAction { model.resize(to: model.shownWidth + ($0 == .increment ? 20 : -20)) }
    }
}

/// Where a row of the sidebar stands.
enum SidebarPlace: Equatable {
    case edge
    /// In a project, set in under its name.
    case inside
    /// Handed out by the record over it: hung on the line that comes down from that one's mark, which
    /// ends at the last.
    case under(last: Bool)

    var isUnder: Bool { if case .under = self { true } else { false } }
    var height: CGFloat { isUnder ? 28 : 32 }
    /// How far its mark is set in on its ground, past a row's own room, and its ground from the edge.
    var inner: CGFloat { self == .edge ? 0 : isUnder ? 3 : 12 }
    var outer: CGFloat { isUnder ? 32 : 0 }
    /// The middle of the mark of a record in a project, which the line comes down from.
    static let line: CGFloat = 9 + SidebarPlace.inside.inner + 8
}

private extension View {
    /// On its ground at `place`, with the line it hangs on.
    func hung(_ place: SidebarPlace) -> some View {
        padding(.leading, place.outer).overlay(alignment: .leading) {
            if case .under(let last) = place { UnderLine(last: last).stroke(Color.line2).frame(width: 9).padding(.leading, SidebarPlace.line).allowsHitTesting(false) }
        }
    }
}

/// Down from the row above to this one's middle, or past it to the next, and across to its mark.
private struct UnderLine: Shape {
    let last: Bool

    func path(in rect: CGRect) -> Path {
        var p = Path()
        p.move(to: CGPoint(x: 0.5, y: 0))
        p.addLine(to: CGPoint(x: 0.5, y: last ? rect.midY : rect.maxY))
        p.move(to: CGPoint(x: 0.5, y: rect.midY))
        p.addLine(to: CGPoint(x: rect.maxX, y: rect.midY))
        return p
    }
}

/// One line of the sidebar: a mark, the words, a quiet end. The page it opens is lit.
struct SidebarRow<Lead: View, Trail: View>: View {
    let title: String
    var selected = false
    /// How many things there wait on the person.
    var waiting = 0
    /// It is at work or waits, so its words stand out of the rest.
    var bright = false
    var faint = false
    var help = ""
    var place = SidebarPlace.edge
    let action: () -> Void
    @ViewBuilder var lead: Lead
    @ViewBuilder var trail: Trail

    var body: some View {
        Button(action: action) {
            HStack(spacing: 9) {
                lead.frame(width: 16).foregroundStyle(selected ? Color.accent : .dim)
                Text(title).font(place.isUnder ? .note : .text).lineLimit(1).truncationMode(.tail)
                    .foregroundStyle(faint ? Color.faint(on: selected) : selected || bright ? Color.ink : .dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                trail.font(.fine).foregroundStyle(Color.faint(on: selected)).lineLimit(1).fixedSize()
                if waiting > 0 {
                    Text(verbatim: "\(waiting)").font(.fine.weight(.semibold)).foregroundStyle(Color.you)
                        .accessibilityLabel(L.text("\(waiting) 件待处理"))
                }
            }
            .padding(.leading, 9 + place.inner).padding(.trailing, 8).frame(minHeight: place.height)
            .background(selected ? Color.picked : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        .hung(place)
        .help(help)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

extension SidebarRow where Trail == EmptyView {
    init(title: String, selected: Bool = false, waiting: Int = 0, bright: Bool = false, faint: Bool = false, help: String = "", place: SidebarPlace = .edge, action: @escaping () -> Void, @ViewBuilder lead: () -> Lead) {
        self.init(title: title, selected: selected, waiting: waiting, bright: bright, faint: faint, help: help, place: place, action: action, lead: lead, trail: { EmptyView() })
    }
}

/// The name of a part of the sidebar, with its own actions at the end.
struct SidebarHead<Actions: View>: View {
    let title: String
    @ViewBuilder var actions: Actions

    var body: some View {
        HStack(spacing: 0) {
            Text(title).font(.note).foregroundStyle(Color.faint).lineLimit(1).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            actions
        }
        .padding(.leading, 8).padding(.trailing, 2)
        .frame(minHeight: 26).padding(.top, 14).padding(.bottom, 2)
    }
}

/// The name of what projects removed long ago left: a click folds it, and all of it can go at once.
private struct LeftoversHead: View {
    let model: SidebarModel
    let waiting: Int
    let delete: () -> Void

    var body: some View {
        let open = model.leftoversOpen
        HStack(spacing: 0) {
            Button { model.leftoversOpen.toggle() } label: {
                HStack(spacing: 0) {
                    Image(systemName: "chevron.down").font(.icon(.small, .semibold)).turns(-90, when: !open).frame(width: 26, height: 26)
                    Text(L.text("以前移除的项目留下的")).font(.note).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
                }
                .foregroundStyle(Color.faint).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(L.text("以前移除的项目留下的"))
            .accessibilityValue(open ? L.text("已展开") : L.text("已折叠"))
            if !open, waiting > 0 {
                Text(verbatim: "\(waiting)").font(.fine.weight(.semibold)).foregroundStyle(Color.you).padding(.trailing, 4)
                    .accessibilityLabel(L.text("\(waiting) 件待处理"))
            }
            IconButton(symbol: "trash", label: L.text("全部删除…"), size: .small, color: .faint, action: delete)
        }
        .padding(.trailing, 2).hoverable(Radius.control).padding(.top, 6)
        .contextMenu { Button(L.text("全部删除…"), role: .destructive, action: delete) }
    }
}

/// A project's name over what was done in it, a title: a click opens its page, the mark after it folds
/// what is in it, the plus starts something there. Dragged, or with ⌥↑ and ⌥↓, the project moves.
struct ProjectHead: View {
    /// What the list scrolls to.
    struct Place: Hashable { let id: String }
    static let height: CGFloat = 34
    /// The room over it.
    static let gap: CGFloat = 6

    let stores: AppStores
    let group: SidebarView.Group
    let folded: Bool
    @Local private var adding = false
    @Local private var plusId = UUID()
    @Local private var projectHubId = UUID()
    @Local private var foldId = UUID()
    /// It has the keyboard, for ⌥↑ and ⌥↓: from a click on it on.
    @FocusState private var focused: Bool
    /// The ring round it: not for a click, which the person sees.
    @Local private var ring = false
    @Local private var clicked = false
    private var store: AppStore { stores.root }
    private var model: SidebarModel { stores.sidebar }

    var body: some View {
        let on = store.screen == .project(group.id) || store.screen == .start(.project(group.id)) || store.screen == .memory(group.id)
        HStack(spacing: 0) {
            let name = Text(group.name).font(.section).lineLimit(1).padding(.leading, 8)
            Button {
                guard model.clicks else { return }
                clicked = !focused
                focused = true
                store.open(.project(group.id))
            } label: {
                // Room after the name for the mark, which lies over it.
                HStack(spacing: 0) { name; Color.clear.frame(width: 28, height: 1) }
                    .frame(maxWidth: .infinity, minHeight: Self.height, alignment: .leading).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .focused($focused).focusEffectDisabled(!ring)
            .onChange(of: focused) { (ring, clicked) = (focused && !clicked, false) }
            .onKeyPress(keys: [Shortcut.projectUp.key, Shortcut.projectDown.key], phases: [.down, .repeat]) { key in
                guard key.modifiers.intersection([.option, .command, .shift, .control]) == Shortcut.projectUp.modifiers else { return .ignored }
                ring = true
                model.move(group.id, by: key.key == Shortcut.projectUp.key ? -1 : 1)
                return .handled
            }
            .help(L.text("\(group.name)\n拖动可以调整顺序，也可以按 ⌥↑ 或 ⌥↓"))
            .accessibilityActions { MoveProject(model: model, id: group.id) }
            .overlay(alignment: .leading) {
                HStack(spacing: 0) { name.hidden(); mark(on: on) }
            }
            if folded, group.waiting > 0 {
                Text(verbatim: "\(group.waiting)").font(.fine.weight(.semibold)).foregroundStyle(Color.you).padding(.trailing, 4)
            }
            IconButton(symbol: "plus", label: L.text("在 \(group.name) 里新建"), color: .faint(on: on)) { if model.clicks { adding.toggle() } }
                .probedButton(L.text("在 \(group.name) 里新建"), id: plusId) { adding.toggle() }
                .picker(isPresented: $adding, width: 270, upTo: 360) {
                    PickSection(L.text("在 \(group.name) 里新建"))
                    if let projectHub = store.projectHub {
                        let person = store.person(.employee(projectHub.employee))
                        let talk = { adding = false; store.startsWork?.prepare(projectHub, in: group.id) }
                        PickRow(title: person.name, detail: projectHub.line, action: talk) { Face(person, size: 20) }
                            .probedButton(projectHub.talk, id: projectHubId, action: talk)
                    }
                    PickRow(title: L.text("对话或团队任务"), detail: L.text("选一个人是对话，选几个人是团队")) {
                        adding = false
                        store.open(.start(.project(group.id)))
                    } lead: { Image(systemName: "plus").frame(width: 20) }
                    PickRow(title: L.text("值班"), detail: L.text("让一个人按时间来看一眼")) {
                        adding = false
                        stores.loops.newLoop(in: group.id)
                    } lead: { Image(systemName: "clock").frame(width: 20) }
                }
        }
        .padding(.trailing, 2)
        .background(on ? Color.picked : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
        .hoverable(Radius.control)
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(Sidebar.list)) } action: { model.heads[group.id] = $0 }
        .onDisappear { model.heads[group.id] = nil }
        .padding(.top, Self.gap)
        .contextMenu { if let p = store.project(group.id) { ProjectMenu(stores: stores, project: p) } }
    }

    private func mark(on: Bool) -> some View {
        let label = folded ? L.text("展开 \(group.name)") : L.text("折叠 \(group.name)"), fold = { if model.clicks { model.fold(group.id) } }
        return Button(action: fold) {
            Image(systemName: "chevron.down").font(.icon(.small, .semibold)).foregroundStyle(Color.faint(on: on))
                .turns(-90, when: folded)
                .frame(width: 28, height: 28).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.chip)
        .accessibilityLabel(label)
        .probedButton(label, id: foldId, action: fold)
    }
}

/// A repository on its way in, or one that did not come.
private struct CloningRow: View {
    let store: AppStore
    let clone: SidebarView.Cloning

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 8) {
                Text(clone.name).font(.section).lineLimit(1)
                Group {
                    if clone.failed { Image(systemName: "exclamationmark.circle").foregroundStyle(Color.del) } else { ProgressView().controlSize(.mini) }
                }
                .frame(width: 16)
                Spacer(minLength: 6)
                Text(clone.line).font(.fine).foregroundStyle(Color.faint)
                IconButton(symbol: "xmark", label: clone.failed ? L.text("去掉") : L.text("取消克隆"), size: .small, color: .faint) {
                    Task { await store.mutate(.delete, "/api/setup/clones/\(API.q(clone.id))", .null) { await store.loadRuns() } }
                }
            }
            if let why = clone.why { Text(why).font(.fine).foregroundStyle(Color.del).fixedSize(horizontal: false, vertical: true) }
        }
        .padding(.leading, 8).padding(.trailing, 2).padding(.vertical, 4)
        .help(clone.path)
    }
}

/// Where the changes a deleted project's branches do not have were kept, until the person closes it.
private struct KeptNotice: View {
    let store: AppStore
    let kept: SidebarView.Kept
    @Local private var showId = UUID()
    @Local private var closeId = UUID()

    var body: some View {
        HStack(alignment: .top, spacing: 4) {
            VStack(alignment: .leading, spacing: 2) {
                Text(kept.line).fixedSize(horizontal: false, vertical: true)
                Button(L.text("在 Finder 中显示"), action: show).buttonStyle(.textLink)
                    .probedButton(L.text("在 Finder 中显示"), id: showId, action: show)
            }
            .help(kept.files.joined(separator: "\n"))
            Spacer(minLength: 0)
            IconButton(symbol: "xmark", label: L.text("关闭"), size: .small, color: .faint, action: close)
                .probedButton(L.text("关闭"), id: closeId, action: close)
        }
    }

    private func show() { store.services.effects.reveal(URL(fileURLWithPath: kept.show)) }

    private func close() {
        Task { await store.mutate(.delete, "/api/kept-patches/\(API.q(kept.id))?until=\(kept.keptAt)", .null) { await store.loadRuns() } }
    }
}

/// What the sidebar says at its foot: a new Janus, changes a project's deletion kept, news of the
/// library's sources, a service on another address than configured.
private struct SidebarNotices: View {
    let stores: AppStores
    private var store: AppStore { stores.root }

    var body: some View {
        let sources = stores.library.sourceUpdates
        VStack(alignment: .leading, spacing: 4) {
            UpdateBadge(store: store)
            ForEach(store.sidebar.kept) { KeptNotice(store: store, kept: $0) }
            if !sources.isEmpty {
                Button(L.text("\(sources.count) 个资源来源有更新")) { store.openLibrary(.skill) }
                    .buttonStyle(.textLink)
                    .help(sources.map { $0["repo"].str }.joined(separator: L.text("、")) + L.text("：GitHub 上有新的提交，打开资源库更新"))
            }
            if let n = store.serverNotice { Text(n).foregroundStyle(Color.you).fixedSize(horizontal: false, vertical: true) }
        }
        .font(.fine).foregroundStyle(Color.dim)
        .padding(.horizontal, 8)
    }
}

/// A new Janus, in a line: how far it is and what to do, in the update page's own words.
struct UpdateBadge: View {
    let store: AppStore

    var body: some View {
        let updater = store.services.updater, status = updater.status
        switch updater.state {
        case .available:
            Button(status.title) { store.openSettings(.updates) }.buttonStyle(.textLink)
                .help(L.text("去「设置 › 通用」看更新内容、下载更新"))
        case .downloading(let progress):
            VStack(alignment: .leading, spacing: 5) {
                HStack(spacing: 6) {
                    Button(status.title) { store.openSettings(.updates) }.buttonStyle(.bare).lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 0)
                    Text(verbatim: "\(progress.percent)%").monospacedDigit()
                }
                ProgressBar(progress.fraction, label: status.title, height: 3)
            }
        case .verifying, .relaunching:
            HStack(spacing: 6) { ProgressView().controlSize(.mini); Text(status.title).lineLimit(1).truncationMode(.middle) }
        case .ready:
            HStack(spacing: 6) {
                Text(status.title).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 0)
                act(status)
            }
            .help(status.note)
        case .failed(.install, let problem):
            VStack(alignment: .leading, spacing: 2) {
                Text(status.title).foregroundStyle(Color.del).fixedSize(horizontal: false, vertical: true)
                act(status)
            }
            .help(problem.line)
        case .idle, .checking, .upToDate, .failed(.check, _):
            EmptyView()
        }
    }

    @ViewBuilder private func act(_ status: UpdateStatus) -> some View {
        if let action = status.action {
            Button(action.label) { Task { await store.update(action) } }.buttonStyle(.textLink).fixedSize()
        }
    }
}

private extension ClosedRange where Bound == CGFloat {
    func clamp(_ v: CGFloat) -> CGFloat { Swift.min(Swift.max(v, lowerBound), upperBound) }
}
