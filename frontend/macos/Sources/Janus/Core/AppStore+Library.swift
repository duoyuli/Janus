import Foundation

/// The resource library's requests (Settings › 资源库): each one, then the library read again, so
/// the pages only say what to do and show what came back.
// @project-doc docs/domains/20261116-resource_library.md#sources
extension AppStore {
    var libraryResources: [JSON] { library?["resources"].array ?? [] }
    var librarySources: [JSON] { library?["sources"].array ?? [] }

    func loadLibrary() async {
        let context = L.text("读取资源库失败")
        let again: @MainActor () async -> Void = { [weak self] in await self?.loadLibrary() }
        if await !refresh(\.library, "/api/library", context: context, retry: again, { $0 }), library == nil {
            // The pages show an empty library rather than wait for one.
            library = ["resources": [], "sources": []]
        }
        await refresh(\.recommended, "/api/library/recommended", context: context, retry: again) { $0 }
    }

    /// One request of the library's, then the library read again; a refusal shows as a toast. The
    /// server's answer, or nil when it refused.
    @discardableResult
    private func libraryDo(_ request: () async throws -> JSON) async -> JSON? {
        do {
            let r = try await request()
            await loadLibrary()
            return r
        } catch {
            fail(error)
            return nil
        }
    }

    /// Prepares a server again: a command started once in its sandbox, a URL reached; its tools counted.
    func warmMcp(_ id: String) async {
        do { _ = try await api.post("/api/library/mcp/\(API.q(id))/warm") } catch { fail(error) }
        await loadLibrary()
    }

    /// Sources whose remote moved on since the last fetch (the server checks every few hours).
    var sourceUpdates: [JSON] { librarySources.filter { $0["updateAvailable"].truthy } }

    /// Whether the MCP router gives agents `run_code` (code mode); on unless turned off.
    var codeMode: Bool { library?["codeMode"].bool ?? true }

    /// Turn code mode on or off for the sessions that start from now on.
    // @project-doc docs/domains/20261116-resource_library.md#mcp_router
    func setCodeMode(_ on: Bool) async {
        await saveLibrarySetting("/api/library/code-mode", ["enabled": JSON(on)]) { r in self.library?["codeMode"] = r["enabled"] }
    }

    /// Whether a GitHub source with new commits is updated on its own; on unless turned off.
    var autoUpdateSources: Bool { library?["autoUpdate"].bool ?? true }

    /// Turn auto-update on or off; turned on, the server updates the sources already waiting.
    // @project-doc docs/domains/20261116-resource_library.md#sources
    func setAutoUpdateSources(_ on: Bool) async {
        await saveLibrarySetting("/api/library/settings", ["autoUpdate": JSON(on)]) { r in self.library?["autoUpdate"] = r["autoUpdate"] }
    }

    /// Save one of the library's settings and keep what the server answered.
    private func saveLibrarySetting(_ path: String, _ body: JSON, keep: (JSON) -> Void) async {
        do { keep(try await api.put(path, body)) } catch { fail(error) }
    }

    /// Ask every remote now, instead of waiting for the server's next round.
    func checkSources() async {
        // With auto-update on, the check fetches what moved on: as long as a few clones.
        if let r = await libraryDo({ try await api.post("/api/library/sources/check", timeout: 600) }) { show(r["text"].str) }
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
        show(said.joined(separator: "\n"))
    }

    /// An MCP server open in the library's editor: what the editor starts from, the server as the
    /// library lists it (nil for a new one), whether it opens on the form or the JSON, and what to
    /// fill in (a recommended server that needs a key).
    struct McpEditing: Identifiable {
        /// The server the editor opens on, as the service wrote it out.
        let edit: McpEdit
        let item: JSON?
        var json = false
        var note = ""
        var id: String { edit.draft.id }
    }

    /// Opens the MCP editor on a new server, or on a saved one read whole first, values included.
    func editMcp(_ item: JSON?, json: Bool = false) async {
        do {
            guard let item else {
                editingMcp = McpEditing(edit: try await mcpEdit(McpDraft()), item: nil, json: json)
                return
            }
            let start = try await api.get("/api/library/mcp/\(API.q(item["id"].str))/draft")
            editingMcp = McpEditing(edit: McpEdit(start), item: item, json: json)
        } catch { fail(error) }
    }

    /// Adds a recommended skill or server (`kind`: skill or mcp): the service imports or adds it, or hands back the editor
    /// for a server that needs a key.
    func addRecommended(_ kind: String, _ id: String) async {
        do {
            let r = try await api.post("/api/library/recommended/add", ["kind": JSON(kind), "id": JSON(id)], timeout: 240)
            if r["editor"].exists {
                editingMcp = McpEditing(edit: McpEdit(r["editor"]), item: nil, note: r["editor"]["note"].str)
                return
            }
            await loadLibrary()
            show(r["message"].str)
        } catch {
            await loadLibrary()
            fail(error)
        }
    }

    /// A skill read whole, for its editor.
    func librarySkill(_ id: String) async throws -> JSON {
        try await api.get("/api/library/resources/\(API.q(id))")
    }

    /// Copy a folder skill again; the server says whether it changed.
    func refreshResource(_ id: String) async {
        if let r = await libraryDo({ try await api.post("/api/library/resources/\(API.q(id))/refresh") }) { show(r["text"].str) }
    }

    func deleteResource(_ id: String) async {
        await libraryDo { try await api.delete("/api/library/resources/\(API.q(id))"); return [:] }
    }

    /// The skills a folder on this Mac holds, and which of them are imported already.
    func scanSkillFolder(_ path: String) async throws -> JSON {
        try await api.post("/api/library/skills/scan", ["path": JSON(path)])
    }

    /// Import `paths` from the folder `path` scanned: what was imported and the warnings.
    func importSkills(from path: JSON, _ paths: [String]) async throws -> JSON {
        let r = try await api.post("/api/library/skills/import", ["path": path, "paths": JSON(paths)])
        await loadLibrary()
        return r
    }

    /// Add a Git source: the source, with the skills it offers.
    func addLibrarySource(_ url: String) async throws -> JSON {
        let s = try await api.post("/api/library/sources", ["url": JSON(url)], timeout: 240)
        await loadLibrary()
        return s
    }

    /// Import `paths` from source `id`: the items imported.
    func importFromSource(_ id: String, _ paths: [String]) async throws -> [JSON] {
        let r = try await api.post("/api/library/sources/\(API.q(id))/import", ["paths": JSON(paths)])
        await loadLibrary()
        return r.array
    }

    func deleteLibrarySource(_ id: String) async {
        await libraryDo { try await api.delete("/api/library/sources/\(API.q(id))"); return [:] }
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
}
