import Foundation
import JanusBase
import JanusWire

extension AppStore {
    /// Prepares a server again: a command started once in its sandbox, a URL reached; its tools counted.
    package func warmMcp(_ id: String) async {
        await mutate(.post, "/api/library/mcp/\(API.q(id))/warm", then: { await self.tell(.library) })
    }

    /// An MCP server open in the library's editor: what the editor starts from, the server as the
    /// library lists it (nil for a new one), whether it opens on the form or the JSON, and what to
    /// fill in (a recommended server that needs a key).
    package struct McpEditing: Identifiable {
        /// The server the editor opens on, as the service wrote it out.
        package let edit: McpEdit
        package let item: JSON?
        package var json = false
        package var note = ""

        package init(edit: McpEdit, item: JSON?, json: Bool = false, note: String = "") {
            self.edit = edit
            self.item = item
            self.json = json
            self.note = note
        }
        package var id: String { edit.draft.id }
    }
}
