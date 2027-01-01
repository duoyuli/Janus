import JanusBase
import JanusWire

// The agents an agent handed work to by itself, opened in the panel: each has a page of its own, read from its
// agent and never written to. The record it works in says when to read it again.

/// Whose page a `RecordModel` is, when it is a subagent's.
package struct Within {
    package private(set) weak var host: RecordModel?
    package let id: String
}

/// A subagent opened in the panel, as its tab names it.
package struct SubagentTab: Hashable {
    package let id: String
    package let name: String
}

extension RecordModel {
    /// Opens all that `line`'s subagent did beside the conversation; from another's page, as one more on the way there.
    package func openSubagent(_ line: ServedSubagent) {
        let host = within?.host ?? self, tab = SubagentTab(id: line.id, name: line.name)
        host.subagents = within == nil ? [tab] : host.subagents + [tab]
        host.panel = .subagent(line.id)
    }

    /// Back to the one it was opened from.
    package func leaveSubagent() {
        guard let before = subagents.dropLast().last else { return }
        panel = .subagent(before.id)
    }

    /// Read what the panel shows of a subagent, and let go of what it showed before.
    func followSubagent() {
        guard case .subagent(let id)? = panel else {
            subagent?.close()
            subagent = nil
            subagents = []
            return
        }
        // Those opened from it go with it; one named from elsewhere stands alone.
        subagents = subagents.firstIndex { $0.id == id }.map { Array(subagents.prefix(through: $0)) } ?? [SubagentTab(id: id, name: "")]
        guard subagent?.within?.id != id else { return }
        subagent?.close()
        let next = RecordModel(id: self.id, owner: owner, store: store, within: Within(host: self, id: id))
        subagent = next
        subagentMoved = moved(id)
        Task { await next.read() }
    }

    /// The subagent shown did more, or is done: its page reads it again, at the pace of any page.
    func readSubagentOn() {
        guard let shown = subagent, let id = shown.within?.id else { return }
        let now = moved(id)
        guard now != subagentMoved else { return }
        subagentMoved = now
        shown.relisted()
    }

    /// How far subagent `id` has got, by the newest frames; nil once it is not at work.
    private func moved(_ id: String) -> Int? { preview.values.lazy.compactMap { $0.subagents[id]?.moved }.first }
}
