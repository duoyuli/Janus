import Foundation
import JanusBase
import JanusWire

extension AppStore {
    /// Open team `team`'s shared context with `lines` (a memory, a lead's suggestions) added at
    /// the end, unsaved: the service writes the draft (`POST /api/teams/{id}/shared-context/draft`).
    package func editSharedContext(_ team: JSON, adding lines: [String]) async {
        do {
            let draft = try await api.post("/api/teams/\(API.q(team["id"].str))/shared-context/draft", ["lines": .array(lines.map { JSON($0) })])
            var opened = team
            opened["sharedContext"] = draft["text"]
            editingSharedContext = opened
        } catch {
            fail(error, context: L.text("打开共享资料失败"))
        }
    }
}
