import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// The resource library (Settings › 资源库) and its requests: each one, then the library read again
/// (`mutate`), so the pages only say what to do and show what came back.
@Observable @MainActor
package final class LibraryStore {
    let root: AppStore
    let api: API

    /// The resource library: `items` (skills and MCP servers) and `sources`; nil until a page showed it.
    package var library: JSON?
    /// Sources being fetched, so every screen shows the same progress.
    var updatingSources: Set<String> = []
    /// 推荐 on the library's tabs, as the service lists it.
    var recommended: JSON = .null
    /// The MCP server open in its editor.
    var editingMcp: AppStore.McpEditing? {
        get { root.sheet { if case .mcp(let e) = $0 { e } else { nil } } }
        set { root.setSheet(newValue, AppSheet.mcp) { if case .mcp(let e) = $0 { e } else { nil } } }
    }

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    package var libraryResources: [JSON] { library?["resources"].array ?? [] }
    var librarySources: [JSON] { library?["sources"].array ?? [] }

    func items(_ kind: AppStore.LibraryKind) -> [JSON] { libraryResources.filter { AppStore.LibraryKind.of($0) == kind } }

    func source(_ id: String) -> JSON { librarySources.first { $0["id"].str == id } ?? .null }

    package func loadLibrary() async {
        let context = L.text("读取资源库失败")
        let again: @MainActor () async -> Void = { [weak self] in await self?.loadLibrary() }
        if await !root.refresh(self, \.library, "/api/library", context: context, retry: again, { $0 }), library == nil {
            // The pages show an empty library rather than wait for one.
            library = ["resources": [], "sources": []]
        }
        await root.refresh(self, \.recommended, "/api/library/recommended", context: context, retry: again) { $0 }
    }

    /// Sources whose remote moved on since the last fetch (the server checks every few hours).
    package var sourceUpdates: [JSON] { librarySources.filter { $0["updateAvailable"].truthy } }

    /// Whether the MCP router gives agents `run_code` (code mode); on unless turned off.
    package var codeMode: Bool { library?["codeMode"].bool ?? true }

    /// Turn code mode on or off for the sessions that start from now on.
    // @project-doc docs/domains/20261116-resource_library.md#mcp_router_code
    package func setCodeMode(_ on: Bool) async {
        await saveLibrarySetting("/api/library/code-mode", ["enabled": JSON(on)]) { r in self.library?["codeMode"] = r["enabled"] }
    }

    /// Whether a GitHub source with new commits is updated on its own; on unless turned off.
    package var autoUpdateSources: Bool { library?["autoUpdate"].bool ?? true }

    /// Turn auto-update on or off; turned on, the server updates the sources already waiting.
    // @project-doc docs/domains/20261116-resource_library.md#sources
    package func setAutoUpdateSources(_ on: Bool) async {
        await saveLibrarySetting("/api/library/settings", ["autoUpdate": JSON(on)]) { r in self.library?["autoUpdate"] = r["autoUpdate"] }
    }

    /// Save one of the library's settings and keep what the server answered.
    private func saveLibrarySetting(_ path: String, _ body: JSON, keep: (JSON) -> Void) async {
        if let r = await root.mutate(.put, path, body) { keep(r) }
    }

    /// Ask every remote now, instead of waiting for the server's next round.
    func checkSources() async {
        // With auto-update on, the check fetches what moved on: as long as a few clones.
        if let r = await root.mutate(.post, "/api/library/sources/check", timeout: 600, then: loadLibrary) { root.show(r["text"].str) }
    }

    /// Fetch the given sources again (all with updates when nil); items imported from them follow.
    /// Each source's answer says what changed (`text`); they show one after another.
    func updateSources(_ ids: [String]? = nil) async {
        let ids = ids ?? sourceUpdates.map { $0["id"].str }
        guard !ids.isEmpty else { return }
        updatingSources.formUnion(ids)
        var said: [String] = []
        for id in ids {
            do {
                let r = try await api.post("/api/library/sources/\(API.q(id))/update", timeout: 240)
                said.append(r["text"].str)
            } catch { said.append(L.text("更新失败：\(Problem.of(error).line)")) }
            updatingSources.remove(id)
        }
        await loadLibrary()
        root.show(said.joined(separator: "\n"))
    }

    /// Opens the MCP editor on a new server, or on a saved one read whole first, values included.
    package func editMcp(_ item: JSON?, json: Bool = false) async {
        do {
            guard let item else {
                editingMcp = AppStore.McpEditing(edit: try await mcpEdit(McpDraft()), item: nil, json: json)
                return
            }
            let start = try await api.get("/api/library/mcp/\(API.q(item["id"].str))/draft")
            editingMcp = AppStore.McpEditing(edit: McpEdit(start), item: item, json: json)
        } catch { root.fail(error) }
    }

    /// Adds a recommended skill or server: the service imports or adds it, or hands back the editor
    /// for a server that needs a key.
    package func addRecommended(_ kind: AppStore.LibraryKind, _ id: String) async {
        do {
            let r = try await api.post("/api/library/recommended/add", ["kind": JSON(kind.rawValue), "id": JSON(id)], timeout: 240)
            if r["editor"].exists {
                editingMcp = AppStore.McpEditing(edit: McpEdit(r["editor"]), item: nil, note: r["editor"]["note"].str)
                return
            }
            await loadLibrary()
            root.show(r["message"].str)
        } catch {
            await loadLibrary()
            root.fail(error)
        }
    }

    /// Opens a skill written in Janus in its editor, read whole first.
    func editSkill(_ item: JSON) async {
        do {
            let full = try await api.get("/api/library/resources/\(API.q(item["id"].str))")
            root.show(.skill(["id": full["id"], "name": full["name"], "content": full["content"]]))
        } catch { root.fail(error) }
    }

    /// Copy a folder skill again; the server says whether it changed.
    func refreshResource(_ id: String) async {
        if let r = await root.mutate(.post, "/api/library/resources/\(API.q(id))/refresh", then: loadLibrary) { root.show(r["text"].str) }
    }

    /// Delete a skill or an MCP server, once the person confirmed.
    package func remove(_ item: JSON) {
        let note = AppStore.LibraryKind.of(item) == .mcp
            ? L.text("已经开始的不受影响。这个服务器会停下，填过的值一起删除。")
            : L.text("已经开始的不受影响，之后没有人再用到它。")
        guard confirm(L.text("删除 \(item["name"].str)？"), note, ok: L.text("删除")) else { return }
        Task { await deleteResource(item["id"].str) }
    }

    func deleteResource(_ id: String) async {
        await root.mutate(.delete, "/api/library/resources/\(API.q(id))", then: loadLibrary)
    }

    /// The skills a folder on this Mac holds, and which of them are imported already.
    func scanSkillFolder(_ path: String) async throws -> JSON {
        try await api.post("/api/library/skills/scan", ["path": JSON(path)])
    }

    /// Import `paths` from the folder `path` scanned: what was imported and the warnings.
    func importSkills(from path: JSON, _ paths: [String]) async throws -> JSON {
        let r = try await api.post("/api/library/skills/import", ["path": path, "paths": JSON(paths)])
        await loadLibrary()
        saidImported(r["imported"].array)
        return r
    }

    /// Add a Git source: the source, with the skills it offers.
    func addLibrarySource(_ url: String) async throws -> JSON {
        let s = try await api.post("/api/library/sources", ["url": JSON(url)], timeout: 240)
        await loadLibrary()
        return s
    }

    /// Import `paths` from source `id`.
    func importOffers(_ id: String, _ paths: [String]) async {
        if let r = await root.mutate(.post, "/api/library/sources/\(API.q(id))/import", ["paths": JSON(paths)], then: loadLibrary) { saidImported(r.array) }
    }

    private func saidImported(_ items: [JSON]) {
        guard !items.isEmpty else { return }
        root.show(L.text("已导入 \(items.map { $0["name"].str }.joined(separator: L.text("、")))"))
    }

    /// Delete a source with the copy of its repository, once the person confirmed.
    func removeSource(_ s: JSON) {
        guard confirm(L.text("删除来源 \(s["name"].str)？"), L.text("这台 Mac 上的仓库副本会一起删除。"), ok: L.text("删除")) else { return }
        Task { await root.mutate(.delete, "/api/library/sources/\(API.q(s["id"].str))", then: loadLibrary) }
    }

    /// Save a skill from its editor (`id` empty: a new one): the skill saved.
    func saveSkill(_ id: String, _ body: JSON) async throws -> JSON {
        let item = id.isEmpty
            ? try await api.post("/api/library/skills", body)
            : try await api.put("/api/library/skills/\(API.q(id))", body)
        await loadLibrary()
        return item
    }

    /// Save an MCP server from its editor (`id` empty: a new one): the server saved.
    func saveMcp(_ id: String, _ body: JSON) async throws -> JSON {
        let item = id.isEmpty
            ? try await api.post("/api/library/mcp", body)
            : try await api.put("/api/library/mcp/\(API.q(id))", body)
        await loadLibrary()
        return item
    }

    /// Add every server of pasted JSON: the servers added (`items`) and those skipped (`warnings`).
    func importMcp(_ text: String) async throws -> JSON {
        let r = try await api.post("/api/library/mcp/import", ["text": JSON(text)])
        await loadLibrary()
        return r
    }

    /// One edit in the MCP editor: the draft with what was just typed, as the service reads it.
    func mcpEdit(_ d: McpDraft, line: String? = nil, text: String? = nil) async throws -> McpEdit {
        var body: JSON = ["draft": d.wire]
        if let line { body["line"] = JSON(line) }
        if let text { body["text"] = JSON(text) }
        return McpEdit(try await api.post("/api/library/mcp/draft", body))
    }
}

/// The library as the global stream changes it: read again once a page has shown it.
extension LibraryStore: StreamListener {
    package func heard(_ notice: StreamNotice) async {
        if notice == .library, library != nil { await loadLibrary() }
    }

    package func readAll() async {
        if library != nil { await loadLibrary() }
    }
}
