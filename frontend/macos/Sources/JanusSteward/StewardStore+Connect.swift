import AppKit
import Foundation
import JanusBase
import JanusState
import JanusWire

/// Connecting an account to the steward: the requests of its sheet (`StewardConnect`).
extension StewardStore {
    /// Open the sheet that connects `preset` (a row of `setup.presets`).
    package func openConnect(_ preset: JSON) {
        stewardConnect = StewardConnect(preset: preset)
    }

    /// Open the sheet on source `source` again, at its step `at` (`login`, `password`, `check`,
    /// `allow`, `want`, `tools`): signing it in or allowing it again, or changing what it wants.
    /// The other side may take a while to answer; a sheet the person opened meanwhile stays, with
    /// what they typed in it, and the connection is given up.
    package func connectAgain(_ source: JSON, at key: String) async {
        let presets = view?["setup"]["presets"].array ?? []
        guard let preset = presets.first(where: { $0["preset"] == source["connector"]["preset"] }) else { return }
        do {
            let view = try await api.post("/api/steward/connect", ["source": source["id"]], timeout: 60)
            var c = StewardConnect(preset: preset)
            c.take(view)
            if root.sheet != nil {
                if let flow = c.flowId { await root.dropConnect(flow) }
                root.show(L.text("另一个窗口开着，没有打开「\(source["name"].str)」。关掉后再点一次"))
                return
            }
            let keys = c.steps.map { $0["key"].str }
            // Signing in again goes to the step that signs in; a step this kind has not, to the first after the first.
            let wanted = key == "login" ? ["password", "login", "check", "allow"] : key == "want" ? ["want", "tools", "use"] : [key]
            c.step = keys.firstIndex { wanted.contains($0) } ?? 1
            stewardConnect = c
        } catch {
            root.fail(error, context: L.text("没打开"))
        }
    }

    /// One request of the sheet's; the connection it answers with is taken, a refusal is shown in
    /// the sheet. Whether it went.
    @discardableResult
    private func connectDo(_ request: () async throws -> JSON) async -> JSON? {
        stewardConnect?.busy = true
        root.clearSheetProblems()
        defer { stewardConnect?.busy = false }
        do {
            let r = try await request()
            if r["flow"].string != nil { stewardConnect?.take(r) }
            return r
        } catch {
            if stewardConnect != nil { root.fail(error) }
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
    package func connectNext() async {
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
    package func connectAllow() async {
        await connectSend(["allow": true], timeout: 11 * 60)
    }

    /// Open the server's sign-in page in the browser; the global stream says when it came back.
    package func connectLogin() async {
        guard let flow = stewardConnect?.flowId,
              let r = await connectDo({ try await api.post("/api/steward/connect/\(API.q(flow))/login") }),
              let url = URL(string: r["url"].str) else { return }
        await root.services.effects.signIn(at: url)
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
            root.show(L.text("\(c.name) 连上了"))
            await loadSteward()
        }
    }

    /// Close the sheet; the connection under way, if any, is given up.
    package func connectCancel() async {
        let flow = stewardConnect?.flowId
        stewardConnect = nil
        if let flow { await root.dropConnect(flow) }
    }

    /// Read the connection again: the steward changed (the browser came back from signing in).
    func reloadConnect() async {
        guard let flow = stewardConnect?.flowId, let r = try? await api.get("/api/steward/connect/\(API.q(flow))") else { return }
        if stewardConnect?.flowId == flow, stewardConnect?.flow != r { stewardConnect?.take(r) }
    }

    /// Collect the kind of what source `id` skipped as `key` from now on: the server adds a
    /// sentence to what the person wants of it.
    package func collectKind(_ id: String, key: String) async {
        if let r = await root.mutate(.post, "/api/steward/sources/\(API.q(id))/collect-kind", ["key": JSON(key)], failed: L.text("没改成"), then: loadSteward) {
            root.show(r["line"].str)
        }
    }

    /// Sign a connector out: its sign-in goes, what it collected stays.
    package func signOutConnector(_ s: JSON) async {
        await root.mutate(.post, "/api/steward/sources/\(API.q(s["id"].str))/sign-out", failed: L.text("没退出"), then: loadSteward)
    }

    /// Save who the person is (`me`, whole).
    @discardableResult
    package func saveStewardPrivacy(_ body: JSON) async -> Bool {
        await root.mutate(.put, "/api/steward/privacy", body, failed: L.text("没存上"), then: loadSteward) != nil
    }
}
