import Foundation
import JanusBase
import JanusWire

/// Renaming a goal run or a chat from a list (`rename`, docs/domains/20261031-run_lifecycle.md#record_title):
/// the server keeps the title as its rule has it, or says why not.
extension AppStore {
    /// Give run or chat `id` (whose record is `owner`'s) the title `title`. A title the server
    /// refuses (empty, too long) shows as a problem with its reason; the lists follow either way.
    package func rename(_ id: String, owner: Owner, to title: String) async {
        renaming = nil
        do {
            _ = try await api.post("\(owner.path(id))/actions", RunAction.rename(title).body)
        } catch {
            fail(error, context: L.text("改名失败"))
            return
        }
        await loadRuns()
    }
}
