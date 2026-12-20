import AppKit
import Foundation
import JanusBase
import JanusWire

/// Connecting an account to the steward, as its sheet goes through it: the preset it connects (a
/// row of the view's `setup.presets`, with its steps), the connection on the server once begun
/// (`/api/steward/connect`, as it last said), the step shown, the preview, and what the person
/// typed and chose. What it wants, the checks, the tools and every line come from the server.
// @project-doc docs/interfaces/20261206-http_api_steward.md#steward_connect_api
package struct StewardConnect: Equatable {
    package var preset: JSON
    package var flow: JSON?
    package var step = 0
    package var preview: JSON?
    package var busy = false
    /// Why the last request was refused; the server's own are in `flow.problem`.
    package var error: Problem?
    // What the person typed.
    package var url = ""
    package var config = ""
    package var pasting = false
    package var token = ""
    package var header = ""
    package var address = ""
    package var password = ""
    // What the person chose, filled from the connection the first time it comes.
    package var name = ""
    package var want = ""
    /// Whether a server of the person's own is collected, not only looked into.
    package var collects = false
    package var tools: Set<String> = []
    var chose = false
    var choseTools = false

    package init(preset: JSON, flow: JSON? = nil, step: Int = 0, preview: JSON? = nil, busy: Bool = false, error: Problem? = nil, url: String = "", config: String = "", pasting: Bool = false, token: String = "", header: String = "", address: String = "", password: String = "", name: String = "", want: String = "", collects: Bool = false, tools: Set<String> = [], chose: Bool = false, choseTools: Bool = false) {
        self.preset = preset
        self.flow = flow
        self.step = step
        self.preview = preview
        self.busy = busy
        self.error = error
        self.url = url
        self.config = config
        self.pasting = pasting
        self.token = token
        self.header = header
        self.address = address
        self.password = password
        self.name = name
        self.want = want
        self.collects = collects
        self.tools = tools
        self.chose = chose
        self.choseTools = choseTools
    }

    package var steps: [JSON] { preset["steps"].array }
    package var key: String { steps.indices.contains(step) ? steps[step]["key"].str : "" }
    package var flowId: String? { flow?["flow"].string }
    package var signed: Bool { flow?["signed"].str == "done" }

    /// Whether the step has what going on needs: what the server said of the connection, or the
    /// fields the person types filled in (the server checks what they typed, and says why not).
    package var ready: Bool {
        switch key {
        case "login", "check", "allow": signed
        case "password": signed || (!address.trimmingCharacters(in: .whitespaces).isEmpty && !password.isEmpty)
        case "address": pasting ? !config.isEmpty : !url.isEmpty
        case "preview": preview != nil
        default: true
        }
    }

    /// What the person chose, as `preview` and `finish` take it.
    package var choice: JSON {
        var c: JSON = ["name": JSON(name)]
        if let f = flow {
            if !f["want"].isNull { c["want"] = JSON(want) }
            if preset["preset"].str == "custom" { c["uses"] = JSON(collects ? "collect" : "lookup") }
            if choseTools { c["tools"] = .array(f["tools"].array.map { $0["name"] }.filter { tools.contains($0.str) }) }
        }
        return c
    }

    /// Take the connection as the server says it now; the choices from it the first time.
    package mutating func take(_ view: JSON) {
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
    package func dropConnect(_ flow: String) async {
        try? await api.delete("/api/steward/connect/\(API.q(flow))")
    }
}
