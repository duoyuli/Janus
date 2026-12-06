import Foundation

/// The resource library's requests (Settings › 资源库): each one, then the library read again, so
/// the pages only say what to do and show what came back.
// @project-doc docs/domains/20261116-resource_library.md#sources
extension AppStore {
    /// A skill read whole, for its editor.
    func librarySkill(_ id: String) async throws -> JSON {
        try await api.get("/api/library/items/\(API.q(id))")
    }

    /// Copy a folder skill again; the server says whether it changed.
    func refreshLibraryItem(_ id: String) async {
        do {
            let r = try await api.post("/api/library/items/\(API.q(id))/refresh")
            await loadLibrary()
            show(r["text"].str)
        } catch { show(error.localizedDescription) }
    }

    func deleteLibraryItem(_ id: String) async {
        do {
            try await api.delete("/api/library/items/\(API.q(id))")
            await loadLibrary()
        } catch { show(error.localizedDescription) }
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
        do {
            try await api.delete("/api/library/sources/\(API.q(id))")
            await loadLibrary()
        } catch { show(error.localizedDescription) }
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
