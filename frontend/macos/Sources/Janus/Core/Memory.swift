import Foundation

/// A workspace's team memory: the notes its runs' agents keep for the runs after them, and their
/// consolidation (`/api/workspaces/{id}/memories`). Read when the workspace's page shows, and
/// again when the global stream says that workspace's memory changed.
// @project-doc docs/interfaces/20261206-http_api_runs.md#memories
extension AppStore {
    func loadMemories(_ workspace: String) async {
        guard !workspace.isEmpty else { return }
        if let r = try? await api.get("/api/workspaces/\(API.q(workspace))/memories"), memories[workspace] != r { memories[workspace] = r }
    }

    func notes(of workspace: String) -> [JSON] { memories[workspace]?["memories"].array ?? [] }

    /// The person rewrites a note; `false` when the server refused.
    /// Open workspace `ws`'s shared context with `lines` (a note, a lead's suggestions) added at
    /// the end, unsaved: the service writes the draft (`POST /api/workspaces/{id}/shared-context/draft`).
    func editSharedContext(_ ws: JSON, adding lines: [String]) async {
        do {
            let draft = try await api.post("/api/workspaces/\(API.q(ws["id"].str))/shared-context/draft", ["lines": .array(lines.map { JSON($0) })])
            var opened = ws
            opened["sharedContext"] = draft["text"]
            editingSharedContext = opened
        } catch {
            fail(error, context: L.text("打开共享资料失败"))
        }
    }

    func saveMemory(_ note: JSON, _ body: JSON) async -> Bool {
        do {
            _ = try await api.put("/api/memories/\(API.q(note["id"].str))", body)
            await loadMemories(note["workspace"].str)
            return true
        } catch {
            fail(error, context: L.text("保存笔记失败"))
            return false
        }
    }

    func deleteMemory(_ note: JSON) async -> Bool {
        guard confirm(L.text("删除笔记「\(note["title"].str)」？"), L.text("之后的任务不会再读到它。"), ok: L.text("删除")) else { return false }
        do {
            try await api.delete("/api/memories/\(API.q(note["id"].str))")
            await loadMemories(note["workspace"].str)
            return true
        } catch {
            fail(error)
            return false
        }
    }

    /// The versions of a note, newest first (`GET /api/memories/{id}/history`): as it is now, and
    /// each earlier one with what ended it.
    func memoryHistory(_ id: String) async -> JSON? {
        try? await api.get("/api/memories/\(API.q(id))/history")
    }

    /// Put version `seq` of a note back, or with none bring back a note a consolidation took out.
    func restoreMemory(_ id: String, workspace: String, seq: Int? = nil) async -> Bool {
        do {
            _ = try await api.post("/api/memories/\(API.q(id))/restore", seq.map { ["seq": JSON($0)] } ?? [:])
            await loadMemories(workspace)
            return true
        } catch {
            fail(error, context: L.text("恢复笔记失败"))
            return false
        }
    }

    /// What consolidation `run` changed, note by note, and whether it can be undone
    /// (`GET /api/memories/consolidations/{run}`); read when its page shows, and again when the team
    /// memory changes.
    func loadConsolidationChanges(_ run: String) async {
        if let r = try? await api.get("/api/memories/consolidations/\(API.q(run))"), consolidationChanges[run] != r { consolidationChanges[run] = r }
    }

    /// Undo consolidation `run`: the notes it changed that nobody changed since go back.
    func undoConsolidation(_ run: String) async {
        guard confirm(L.text("撤销这次整理？"), L.text("它改写的笔记回到整理之前，删掉的恢复，新写的移到「整理删掉的」。之后又被改过的笔记不动。"), ok: L.text("撤销")) else { return }
        do {
            let r = try await api.post("/api/memories/consolidations/\(API.q(run))/undo", [:])
            await loadConsolidationChanges(run)
            show(r["text"].str)
        } catch { fail(error) }
    }

    /// Consolidate a workspace's notes now, and open the consolidation.
    func consolidate(_ workspace: String) async {
        do {
            let r = try await api.post("/api/workspaces/\(API.q(workspace))/memories/consolidate", [:])
            await loadMemories(workspace)
            await loadRuns()
            open(.run(r["run"].str))
        } catch { fail(error) }
    }
}

/// What the app says about team memory, as the server words it (`GET /api/workspaces/{id}/memories`).
enum MemoryText {
    /// Who wrote a note last and where (`source`), and when.
    static func source(_ m: JSON) -> String { "\(m["source"].str) · \(L.dateTime(m["updatedAt"].double ?? 0))" }

    /// What the server says beside a note, one line each: where it first came from, how often it
    /// was found, the files it rests on and how they are now, and whether its writer had read
    /// outside content. Empty lines are left out.
    static func facts(_ m: JSON) -> [String] {
        ["origin", "usage", "refsLine", "externalLabel"].map { m[$0].str }.filter { !$0.isEmpty }
    }

    /// The colour of a note's kind, as the server picks it (`kindTone`).
    static func tone(_ m: JSON) -> Tone { Tone(rawValue: m["kindTone"].str) ?? .gray }

    /// The colour of what a consolidation did to note change `c`, as the server picks it (`tone`).
    static func didTone(_ c: JSON) -> Tone { c.tone(.blue) }
}
