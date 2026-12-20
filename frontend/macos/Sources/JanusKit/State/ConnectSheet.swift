import AppKit
import Foundation
import JanusBase
import JanusWire

/// Connecting an account to the steward, as its sheet goes through it: the preset it connects (a
/// row of the view's `setup.presets`, with its steps), the connection on the server once begun
/// (`/api/steward/connect`, as it last said), the step shown, the preview, and what the person
/// typed and chose. What it wants, the checks, the tools and every line come from the server.
// @project-doc docs/interfaces/20261206-http_api_steward.md#steward_connect_api
struct StewardConnect: Equatable {
    var preset: JSON
    var flow: JSON?
    var step = 0
    var preview: JSON?
    var busy = false
    /// Why the last request was refused; the server's own are in `flow.problem`.
    var error: Problem?
    // What the person typed.
    var url = ""
    var config = ""
    var pasting = false
    var token = ""
    var header = ""
    var address = ""
    var password = ""
    // What the person chose, filled from the connection the first time it comes.
    var name = ""
    var want = ""
    /// Whether a server of the person's own is collected, not only looked into.
    var collects = false
    var tools: Set<String> = []
    var chose = false
    var choseTools = false

    var steps: [JSON] { preset["steps"].array }
    var key: String { steps.indices.contains(step) ? steps[step]["key"].str : "" }
    var flowId: String? { flow?["flow"].string }
    var signed: Bool { flow?["signed"].str == "done" }

    /// Whether the step has what going on needs: what the server said of the connection, or the
    /// fields the person types filled in (the server checks what they typed, and says why not).
    var ready: Bool {
        switch key {
        case "login", "check", "allow": signed
        case "password": signed || (!address.trimmingCharacters(in: .whitespaces).isEmpty && !password.isEmpty)
        case "address": pasting ? !config.isEmpty : !url.isEmpty
        case "preview": preview != nil
        default: true
        }
    }

    /// What the person chose, as `preview` and `finish` take it.
    var choice: JSON {
        var c: JSON = ["name": JSON(name)]
        if let f = flow {
            if !f["want"].isNull { c["want"] = JSON(want) }
            if preset["preset"].str == "custom" { c["uses"] = JSON(collects ? "collect" : "lookup") }
            if choseTools { c["tools"] = .array(f["tools"].array.map { $0["name"] }.filter { tools.contains($0.str) }) }
        }
        return c
    }

    /// Take the connection as the server says it now; the choices from it the first time.
    mutating func take(_ view: JSON) {
        flow = view
        if !chose {
            chose = true
            name = view["name"].str
            want = view["want"]["text"].string.flatMap { $0.isEmpty ? nil : $0 } ?? view["want"]["default"].str
            collects = view["uses"].str == "collect"
        }
        if !choseTools, view["signed"].str == "done" {
            choseTools = true
            tools = Set(view["tools"].array.filter { $0["on"].truthy }.map { $0["name"].str })
        }
    }
}

extension AppStore {
    /// Give up connection `flow` on the server: the connect sheet closed with one under way.
    func dropConnect(_ flow: String) async {
        try? await api.delete("/api/steward/connect/\(API.q(flow))")
    }
}
