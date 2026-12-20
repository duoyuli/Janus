import Foundation
import JanusBase

/// An MCP server being written in the library's editor: the same server as a form or as JSON in
/// Claude Code's `.mcp.json` shape. The form's fields are bound here; taking a typed command line
/// or JSON apart, writing the server out and the body to save it with are the service's
/// (`POST /api/library/mcp/draft`, `backend/crates/janus-library/src/mcp/view.rs`).
// @project-doc docs/domains/20261116-resource_library.md#mcp
package struct McpDraft: Equatable {
    package enum Transport: String, CaseIterable { case stdio, http, sse }

    /// An environment variable (stdio) or HTTP header (http, sse) and its value.
    package struct Var: Equatable {
        package var name: String
        package var value = ""
        package init(name: String, value: String = "") {
            self.name = name
            self.value = value
        }
    }

    /// The library item being edited; empty for a new server.
    package var id = ""
    package var name = ""
    package var description = ""
    package var transport: Transport = .stdio
    package var command = ""
    package var args: [String] = []
    package var url = ""
    package var vars: [Var] = []

    package init() {}

    /// The draft as the service sends it.
    init(_ j: JSON) {
        id = j["id"].str
        name = j["name"].str
        description = j["description"].str
        transport = Transport(rawValue: j["transport"].str) ?? .stdio
        command = j["command"].str
        args = j["args"].strings
        url = j["url"].str
        vars = j["vars"].array.map { Var(name: $0["name"].str, value: $0["value"].str) }
    }

    /// The draft as the service takes it.
    package var wire: JSON {
        ["id": JSON(id), "name": JSON(name), "description": JSON(description), "transport": JSON(transport.rawValue),
         "command": JSON(command), "args": JSON(args), "url": JSON(url),
         "vars": .array(vars.map { ["name": JSON($0.name), "value": JSON($0.value)] })]
    }
}

/// What the editor draws after an edit, as the service answers it: the draft with the typed
/// command line or JSON taken in, written both ways, the body to save it with, the servers a new
/// server's JSON holds when it holds more than one, and why the JSON can't be taken.
package struct McpEdit: Equatable {
    package var draft: McpDraft
    package var line: String
    package var text: String
    package var body: JSON
    package var several: [String]
    package var error: String?

    package init(_ j: JSON) {
        draft = McpDraft(j["draft"])
        line = j["line"].str
        text = j["json"].str
        body = j["body"]
        several = j["several"].strings
        error = j["error"].string
    }
}
