import Foundation
import JanusBase
import JanusWire

extension AppStore {
    /// Whether `text` is longer than project `project`'s shared context may be, and whether it can
    /// be saved all the same: one that was over already may stay as long or get shorter.
    package func sharedContextLength(_ text: String, of project: Project?) -> (long: Bool, savable: Bool) {
        // Counted as the server counts it.
        let count = { (s: String) in s.trimmingCharacters(in: .whitespacesAndNewlines).unicodeScalars.count }
        let n = count(text), long = n > sharedContextLimit
        return (long, !long || n <= count(project?.sharedContext ?? ""))
    }

    /// Open project `id`'s shared context, with `lines` (a memory, a lead's suggestions) added at
    /// the end, unsaved: the service writes the draft (`POST /api/projects/{id}/shared-context/draft`).
    package func editSharedContext(of id: String, adding lines: [String] = []) async {
        guard let project = project(id) else { return }
        guard !lines.isEmpty else {
            show(.sharedContext(SharedContextDraft(project: id, text: project.sharedContext)))
            return
        }
        do {
            let draft = try await api.post("/api/projects/\(API.q(id))/shared-context/draft", ["lines": .array(lines.map { JSON($0) })])
            show(.sharedContext(SharedContextDraft(project: id, text: draft["text"].str)))
        } catch {
            fail(error, context: L.text("打开共享资料失败"))
        }
    }
}
