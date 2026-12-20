import AppKit
import Foundation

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
    /// Open the sheet that connects `preset` (a row of `setup.presets`).
    func openConnect(_ preset: JSON) {
        stewardConnect = StewardConnect(preset: preset)
    }

    /// Open the sheet on source `source` again, at its step `at` (`login`, `password`, `check`,
    /// `allow`, `want`, `tools`): signing it in or allowing it again, or changing what it wants.
    func connectAgain(_ source: JSON, at key: String) async {
        let presets = steward?["setup"]["presets"].array ?? []
        guard let preset = presets.first(where: { $0["preset"] == source["connector"]["preset"] }) else { return }
        do {
            let view = try await api.post("/api/steward/connect", ["source": source["id"]], timeout: 60)
            var c = StewardConnect(preset: preset)
            c.take(view)
            let keys = c.steps.map { $0["key"].str }
            // Signing in again goes to the step that signs in; a step this kind has not, to the first after the first.
            let wanted = key == "login" ? ["password", "login", "check", "allow"] : key == "want" ? ["want", "tools", "use"] : [key]
            c.step = keys.firstIndex { wanted.contains($0) } ?? 1
            stewardConnect = c
        } catch {
            fail(error, context: L.text("没打开"))
        }
    }

    /// One request of the sheet's; the connection it answers with is taken, a refusal is shown in
    /// the sheet. Whether it went.
    @discardableResult
    private func connectDo(_ request: () async throws -> JSON) async -> JSON? {
        stewardConnect?.busy = true
        stewardConnect?.error = nil
        defer { stewardConnect?.busy = false }
        do {
            let r = try await request()
            if r["flow"].string != nil { stewardConnect?.take(r) }
            return r
        } catch {
            stewardConnect?.error = Problem.of(error)
            return nil
        }
    }

    /// Begin: a preset's connection, or a server's at the address or config typed. Whether it began.
    @discardableResult
    func connectBegin() async -> Bool {
        guard let c = stewardConnect else { return false }
        var body: JSON = ["preset": c.preset["preset"]]
        if c.preset["preset"].str == "custom" {
            if c.pasting { body["config"] = JSON(c.config) } else { body["url"] = JSON(c.url.trimmingCharacters(in: .whitespaces)) }
        }
        return await connectDo { try await api.post("/api/steward/connect", body, timeout: 60) } != nil
    }

    /// The sheet's main button: begin once the person read what it does or gave the address,
    /// check the mail address and app password, go to the next step (previewing on the way to the
    /// preview), and save on the last.
    func connectNext() async {
        guard let c = stewardConnect, c.ready else { return }
        switch c.key {
        case "about", "address":
            if c.flow == nil, !(await connectBegin()) { return }
        case "password" where !c.signed:
            await connectSend(["address": JSON(c.address), "password": JSON(c.password)])
            if stewardConnect?.signed != true { return }
        default: break
        }
        if c.step == c.steps.count - 1 {
            await connectFinish()
            return
        }
        stewardConnect?.step += 1
        if stewardConnect?.key == "preview" { await connectPreview() }
    }

    /// Give the connection a token (with its header) or a mail address and its app password, and
    /// reach it again.
    @discardableResult
    func connectSend(_ body: JSON, timeout: TimeInterval? = nil) async -> Bool {
        guard let flow = stewardConnect?.flowId else { return false }
        return await connectDo { try await api.put("/api/steward/connect/\(API.q(flow))", body, timeout: timeout) } != nil
    }

    /// Have the server ask macOS whether Janus may read the app on this Mac: macOS asks the person
    /// in its own dialog, which may take them a while.
    func connectAllow() async {
        await connectSend(["allow": true], timeout: 11 * 60)
    }

    /// Open the server's sign-in page in the browser; the global stream says when it came back. A
    /// test driving the app goes to it as a browser would, following it back to the service.
    func connectLogin() async {
        guard let flow = stewardConnect?.flowId,
              let r = await connectDo({ try await api.post("/api/steward/connect/\(API.q(flow))/login") }),
              let url = URL(string: r["url"].str) else { return }
        if Snapshots.active {
            _ = try? await URLSession.shared.data(from: url)
        } else {
            NSWorkspace.shared.open(url)
        }
        await reloadConnect()
    }

    func connectPreview() async {
        guard let c = stewardConnect, let flow = c.flowId else { return }
        stewardConnect?.preview = nil
        if let r = await connectDo({ try await api.post("/api/steward/connect/\(API.q(flow))/preview", c.choice, timeout: 120) }) {
            stewardConnect?.preview = r
        }
    }

    /// Save the connection as chosen; the sheet closes and the card takes over.
    func connectFinish() async {
        guard let c = stewardConnect, let flow = c.flowId else { return }
        if await connectDo({ try await api.post("/api/steward/connect/\(API.q(flow))/finish", c.choice) }) != nil {
            stewardConnect = nil
            show(L.text("\(c.name) 连上了"))
            await loadSteward()
        }
    }

    /// Close the sheet; the connection under way, if any, is given up.
    func connectCancel() async {
        let flow = stewardConnect?.flowId
        stewardConnect = nil
        if let flow { await dropConnect(flow) }
    }

    /// Give up connection `flow` on the server.
    func dropConnect(_ flow: String) async {
        try? await api.delete("/api/steward/connect/\(API.q(flow))")
    }

    /// Read the connection again: the steward changed (the browser came back from signing in).
    func reloadConnect() async {
        guard let flow = stewardConnect?.flowId, let r = try? await api.get("/api/steward/connect/\(API.q(flow))") else { return }
        if stewardConnect?.flowId == flow, stewardConnect?.flow != r { stewardConnect?.take(r) }
    }

    /// Collect the kind of what source `id` skipped as `key` from now on: the server adds a
    /// sentence to what the person wants of it.
    func collectKind(_ id: String, key: String) async {
        if let r = await mutate(.post, "/api/steward/sources/\(API.q(id))/collect-kind", ["key": JSON(key)], failed: L.text("没改成"), then: loadSteward) {
            show(r["line"].str)
        }
    }

    /// Sign a connector out: its sign-in goes, what it collected stays.
    func signOutConnector(_ s: JSON) async {
        await mutate(.post, "/api/steward/sources/\(API.q(s["id"].str))/sign-out", failed: L.text("没退出"), then: loadSteward)
    }

    /// Save who the person is (`me`, whole).
    @discardableResult
    func saveStewardPrivacy(_ body: JSON) async -> Bool {
        await mutate(.put, "/api/steward/privacy", body, failed: L.text("没存上"), then: loadSteward) != nil
    }
}
