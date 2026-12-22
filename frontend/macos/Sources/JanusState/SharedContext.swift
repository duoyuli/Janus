import Foundation
import JanusBase
import JanusWire

extension AppStore {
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
