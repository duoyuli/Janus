import AppKit
import JanusBase
import JanusDesign
import JanusWire

/// Deleting a project, and what projects removed long ago left, with everything Janus kept for them.
extension AppStore {
    /// Delete project `project` with everything Janus kept for it, once the person agrees to what
    /// the server says goes; its folder is not touched. True when it went.
    // @project-doc docs/domains/20261031-agents_and_employees.md#project_delete
    package func delete(_ project: Project) async -> Bool {
        let id = project.id
        return await deleteAll(at: "/api/setup/projects/\(API.q(id))", done: L.text("已删除项目「\(project.name)」"), of: { $0 == id }) { self.project(id) == nil }
    }

    /// Delete everything that projects removed long ago left, once the person agrees.
    package func deleteLeftovers() async {
        let there = Set(projects.map(\.id))
        _ = await deleteAll(at: "/api/leftovers", done: L.text("已全部删除"), of: { !there.contains($0) }) { self.sidebar.leftovers == nil }
    }

    /// Ask with the server's words for deleting what is at `path` (`<path>/deletion`), delete it and
    /// leave every page of the projects it is `of`. The server says how it went, or `done` does.
    /// `gone` tells whether nothing of it is listed any more, also when some of it is still to go.
    private func deleteAll(at path: String, done: String, of project: (String) -> Bool, gone: () -> Bool) async -> Bool {
        // The lists may be read again, without them, before the server answers.
        let records = sidebar.rows.filter { $0.project.map(project) ?? false }.map { ($0.id, $0.owner) }
        var said: String?
        do {
            let asked = try await api.get("\(path)/deletion")
            let alert = question(asked["title"].str, asked["text"].str, warnings: asked["warnings"].array.map(\.str), ok: L.text("删除"))
            guard services.effects.ask(alert) else { return false }
            // A run at work is stopped and its changes kept before it goes, each in its own time.
            said = try await api.send(.delete, path, timeout: 1800)["note"].string ?? done
        } catch { fail(error, context: L.text("删除失败")) }
        await loadSetup()
        await loadRuns()
        await inbox.refresh(self)
        guard gone() else { return false }
        if let run, !run.projectId.isEmpty, project(run.projectId) { forget(run.id, run.owner) }
        for (id, owner) in records { forget(id, owner) }
        leavePages(of: project)
        if let said { show(said) }
        return true
    }
}
