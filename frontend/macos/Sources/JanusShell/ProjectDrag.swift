import AppKit
import JanusBase
import JanusDesign
import JanusState
import JanusWire
import Observation
import SwiftUI

/// A project on its way to another place. Every project shows as its name alone meanwhile, in a list
/// that closed up round the one dragged: that one stays under the pointer, whatever stood open over it.
@Observable @MainActor
package final class ProjectDrag {
    package let id: String
    /// The pointer, from the top left of the list's room.
    private(set) var at: CGPoint
    /// Where the first name is, from the top of that room.
    package private(set) var top: CGFloat
    /// How high that room is.
    private let height: CGFloat
    private let order: () -> [String]
    @ObservationIgnored private var scrolling: Task<Void, Never>?
    @ObservationIgnored private var esc: Any?

    /// How high a name is with the room over it.
    static let row: CGFloat = ProjectHead.height + ProjectHead.gap
    /// How far the pointer goes before it drags.
    static let threshold: CGFloat = 4
    /// How near the edge of the room the list moves on.
    private static let edge: CGFloat = 28

    /// Pressed on the name of `id`, which starts at `y`. `order` is the list as it is now, which may change
    /// while the person drags. Esc does `giveUp`.
    init(_ id: String, from y: CGFloat, at: CGPoint, height: CGFloat, order: @escaping () -> [String], giveUp: @escaping () -> Void) {
        (self.id, self.at, self.height, self.order) = (id, at, height, order)
        top = y - ProjectHead.gap - CGFloat(order().firstIndex(of: id) ?? 0) * Self.row
        // Ahead of every other Esc in the window, which would close what is open there.
        esc = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            guard event.keyCode == 53 else { return event }
            MainActor.assumeIsolated(giveUp)
            return nil
        }
    }

    func end() {
        scrolling?.cancel()
        if let esc { NSEvent.removeMonitor(esc) }
        esc = nil
    }

    /// Between which two of the others it lands: the first whose middle is below the pointer comes after it.
    package var gap: Int {
        let ids = order(), from = ids.firstIndex(of: id) ?? ids.count
        return ids.indices.filter { $0 != from && middle($0) <= at.y }.count
    }

    private func middle(_ i: Int) -> CGFloat { top + CGFloat(i) * Self.row + ProjectHead.gap + ProjectHead.height / 2 }

    /// Where the line is drawn: under the name it lands after, over all of them at the top.
    var line: CGFloat {
        let ids = order(), others = ids.indices.filter { ids[$0] != id }
        return gap == 0 ? top + ProjectHead.gap / 2 : top + CGFloat(others[gap - 1] + 1) * Self.row + ProjectHead.gap / 2
    }

    func move(to at: CGPoint) {
        self.at = at
        guard step != 0 else { scrolling?.cancel(); scrolling = nil; return }
        guard scrolling == nil else { return }
        scrolling = Task { [weak self] in
            while !Task.isCancelled, let self, step != 0 {
                top += step
                try? await Task.sleep(for: .milliseconds(16))
            }
            if !Task.isCancelled { self?.scrolling = nil }
        }
    }

    /// How far the list moves now, faster the nearer the pointer is to the edge: not past its end.
    private var step: CGFloat {
        if at.y < Self.edge { return min(speed(Self.edge - at.y), max(0, -top)) }
        // With room for the line under the last one.
        let end = top + CGFloat(order().count) * Self.row + ProjectHead.gap
        if at.y > height - Self.edge { return -min(speed(at.y - height + Self.edge), max(0, end - height)) }
        return 0
    }

    private func speed(_ into: CGFloat) -> CGFloat { 2 + min(into, Self.edge * 2) / 5 }
}

/// The person puts the projects in another order: by dragging one, one place at a time, and back.
extension SidebarModel {
    /// The press on the list, from where it moved on.
    enum Press {
        case none
        /// One that moves nothing: it was no project's, or Esc gave it up. What it is let go over does nothing
        /// either.
        case over
        case drag(ProjectDrag)
    }

    package var drag: ProjectDrag? { if case .drag(let drag) = press { drag } else { nil } }

    /// What the pointer pressed moved on to, `at` from the start of the list's room, `height` high.
    func pointer(from start: CGPoint, at: CGPoint, height: CGFloat) {
        switch press {
        case .over: break
        case .drag(let drag): drag.move(to: at)
        case .none:
            let ids = store.sidebar.projects.map(\.id)
            guard grouping == .project, ids.count > 1, let id = ids.first(where: { heads[$0]?.contains(start) == true }), let head = heads[id] else {
                // Its row may come under it later: a press is a project's or not where it began.
                return press = .over
            }
            let drag = ProjectDrag(id, from: head.minY, at: at, height: height, order: { [store] in store.sidebar.projects.map(\.id) }, giveUp: { [weak self] in self?.dropDrag() })
            press = .drag(drag)
            drag.move(to: at)
        }
    }

    /// The pointer let go: the project goes where the line is.
    func letGo() {
        if let drag {
            let ids = store.sidebar.projects.map(\.id)
            let gap = drag.gap
            dropDrag()
            if ids.contains(drag.id) { move(drag.id, to: ProjectSpot(gap: gap, of: ids.filter { $0 != drag.id })) }
        }
        // The button under the pointer hears of it too, before or after this: a click is one again once
        // the press is over (`pressEnded`).
    }

    /// Everything is where it was; what is still pressed moves nothing more.
    func dropDrag() {
        drag?.end()
        press = .over
    }

    /// The press is over. It may be heard before the pointer letting go, which comes in the same turn: only
    /// what is still dragged after that was taken away by the system.
    func pressEnded() {
        Task {
            if drag != nil { dropDrag() }
            press = .none
        }
    }

    /// Whether a click is one: not the end of a drag.
    var clicks: Bool { if case .none = press { true } else { false } }

    // MARK: Moving

    /// Move project `id` one place up (-1) or down (1), if there is one.
    func move(_ id: String, by step: Int) {
        guard canMove(id, by: step), let i = store.sidebar.projects.firstIndex(where: { $0.id == id }) else { return }
        move(id, to: ProjectSpot(gap: i + step, of: store.sidebar.projects.map(\.id).filter { $0 != id }))
    }

    /// By state there is no order of projects to see it move in.
    func canMove(_ id: String, by step: Int) -> Bool {
        guard grouping == .project, let i = store.sidebar.projects.firstIndex(where: { $0.id == id }) else { return false }
        return store.sidebar.projects.indices.contains(i + step)
    }

    /// Move project `id` to `spot`; ⌘Z takes it back.
    private func move(_ id: String, to spot: ProjectSpot) {
        let ids = store.sidebar.projects.map(\.id)
        guard let i = ids.firstIndex(of: id), let after = spot.moving(id, in: ids) else {
            return store.show(ids.contains(id) ? L.text("原来旁边的项目已经不在了，没有移动") : L.text("这个项目已经不在了"))
        }
        shownProject = id
        guard after != ids else { return }
        store.place(project: id, at: spot)
        let back = ProjectSpot(gap: i, of: ids.filter { $0 != id })
        takeBack { $0.move(id, to: back) }
        let name = store.sidebar.projects.first { $0.id == id }?.name ?? ""
        store.services.effects.announce(L.text("「\(name)」移到了第 \((after.firstIndex(of: id) ?? 0) + 1) 个，共 \(after.count) 个"))
    }

    /// ⌘Z does `back`. A step of its own: the system closes one only when the next event comes, and what
    /// VoiceOver does is none, so two moves would be taken back as one.
    private func takeBack(_ back: @escaping @MainActor (SidebarModel) -> Void) {
        guard let undo else { return }
        let alone = undo.groupingLevel == 0, byEvent = undo.groupsByEvent
        if alone {
            undo.groupsByEvent = false
            undo.beginUndoGrouping()
        }
        undo.registerUndo(withTarget: self) { model in MainActor.assumeIsolated { back(model) } }
        undo.setActionName(L.text("移动项目"))
        if alone {
            undo.endUndoGrouping()
            undo.groupsByEvent = byEvent
        }
    }
}

/// The list of projects as one is dragged through it: the names, a line where it lands, and its name at
/// the pointer.
struct DraggedProjects: View {
    let drag: ProjectDrag
    let projects: [SidebarView.Group]

    var body: some View {
        let dragged = projects.first { $0.id == drag.id }
        ZStack(alignment: .topLeading) {
            VStack(spacing: 0) {
                ForEach(projects) { p in
                    HStack(spacing: 0) {
                        Text(p.name).font(.section).lineLimit(1).padding(.leading, 8)
                        Image(systemName: "chevron.right").font(.icon(.small, .semibold)).foregroundStyle(Color.faint).frame(width: 28)
                        Spacer(minLength: 0)
                    }
                    .frame(height: ProjectHead.height).padding(.top, ProjectHead.gap)
                    .opacity(p.id == drag.id ? 0.32 : 1)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            .offset(y: drag.top)
            Capsule().fill(Color.accent).frame(height: 2).padding(.horizontal, 8).offset(y: drag.line - 1)
            Text(dragged?.name ?? "").font(.section).lineLimit(1).truncationMode(.tail)
                .padding(.horizontal, 10).padding(.vertical, 5)
                .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.control))
                .overlay { RoundedRectangle(cornerRadius: Radius.control).strokeBorder(Color.line2) }
                .shadow(color: .black.opacity(0.14), radius: 8, y: 2)
                .visualEffect { [at = drag.at] name, all in
                    // At the pointer, and all of it in the list's room, over the line at its foot.
                    let room = all.bounds(of: .named(Sidebar.list))?.size ?? .zero
                    return name.offset(x: max(0, min(at.x + 14, room.width - all.size.width)), y: max(0, min(at.y + 8, room.height - all.size.height - ProjectHead.gap)))
                }
        }
        // The least as well: without it the names, once more than fit, make this higher than the list's room.
        .frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity, alignment: .topLeading)
        .clipped()
        .allowsHitTesting(false).accessibilityHidden(true)
    }
}
