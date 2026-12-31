import Foundation
import JanusBase
import JanusWire

/// Where a project goes, by the two it comes between; nil is that end of the list. Named by its
/// neighbours, it holds for a list others were added to or deleted from since (`Between` in
/// `backend/crates/janus-library/src/order.rs`).
package struct ProjectSpot: Equatable {
    package let after: String?
    package let before: String?

    package init(after: String?, before: String?) {
        (self.after, self.before) = (after, before)
    }

    /// Between those at `gap - 1` and `gap` of `others`, the list without the project.
    package init(gap: Int, of others: [String]) {
        self.init(after: gap > 0 ? others[gap - 1] : nil, before: gap < others.count ? others[gap] : nil)
    }

    var json: JSON { ["after": JSON(after), "before": JSON(before)] }

    /// `ids` with `id` moved here, as the server will have it; nil when neither neighbour is there.
    package func moving(_ id: String, in ids: [String]) -> [String]? {
        guard ids.contains(id) else { return nil }
        var others = ids.filter { $0 != id }
        let gap: Int? = if let i = after.flatMap(others.firstIndex) { i + 1 } else if let i = before.flatMap(others.firstIndex) { i }
            else if after == nil, before != nil { 0 } else if before == nil, after != nil { others.count } else { nil }
        guard let gap else { return nil }
        others.insert(id, at: gap)
        return others
    }
}

/// The moves the server has not answered for. The sidebar shows them made: one read meanwhile still has
/// the projects where they were.
struct ProjectMoves {
    private var waiting: [(id: String, to: ProjectSpot)] = []
    /// The order the server last had, which the list goes back to when it does not take a move.
    private var settled: [String] = []
    /// The request on its way, which the next one waits for: they arrive in the order they were made.
    var sending: Task<Bool, Never>?

    mutating func add(_ id: String, to: ProjectSpot, from ids: [String]) {
        if waiting.isEmpty { settled = ids }
        waiting.append((id, to))
    }

    /// The first was answered: with the order that made, or not taken.
    mutating func answered(_ ids: [String]?) {
        waiting.removeFirst()
        if let ids { settled = ids }
    }

    func on(_ view: SidebarView) -> SidebarView { waiting.isEmpty ? view : made(on: view) }

    /// `view` as the server last had it, with what still waits.
    func again(on view: SidebarView) -> SidebarView { made(on: view.ordered(settled)) }

    private func made(on view: SidebarView) -> SidebarView {
        let ids = view.projects.map(\.id)
        return view.ordered(waiting.reduce(ids) { ids, move in move.to.moving(move.id, in: ids) ?? ids })
    }
}

/// The order of the projects, which the person puts them in in the sidebar and every list of them has.
extension AppStore {
    /// Move project `id` to `spot`: at once here, then on the server. Whether the server took it; one
    /// it does not take goes back.
    @discardableResult
    package func place(project id: String, at spot: ProjectSpot) -> Task<Bool, Never> {
        projectMoves.add(id, to: spot, from: sidebar.projects.map(\.id))
        sidebar = projectMoves.on(sidebar)
        let before = projectMoves.sending
        let task = Task { () -> Bool in
            _ = await before?.value
            var ids: [String]?
            do {
                ids = try await api.post("/api/projects/\(API.q(id))/place", spot.json)["ids"].array.map(\.str)
            } catch {
                fail(error, context: L.text("移动项目失败"))
            }
            projectMoves.answered(ids)
            // A read asked for before the answer has the order from before it.
            _ = readOrder.land(\AppStore.sidebar, readOrder.begin(\AppStore.sidebar))
            sidebar = projectMoves.again(on: sidebar)
            await loadRuns()
            return ids != nil
        }
        projectMoves.sending = task
        return task
    }
}
