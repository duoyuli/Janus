import Foundation

/// A team memory: the memories its runs' agents keep for the runs after them, and their
/// consolidation (`/api/teams/{id}/memories`). Read when the team's page shows, and
/// again when the global stream says that team's memory changed.
// @project-doc docs/interfaces/20261206-http_api_runs.md#memories
extension AppStore {
    func loadMemories(_ team: String) async {
        guard !team.isEmpty else { return }
        if let r = try? await api.get("/api/teams/\(API.q(team))/memories"), memories[team] != r { memories[team] = r }
    }

    func memoryList(of team: String) -> [JSON] { memories[team]?["memories"].array ?? [] }

    /// The person rewrites a memory; `false` when the server refused.
    /// Open team `team`'s shared context with `lines` (a memory, a lead's suggestions) added at
    /// the end, unsaved: the service writes the draft (`POST /api/teams/{id}/shared-context/draft`).
    func editSharedContext(_ team: JSON, adding lines: [String]) async {
        do {
            let draft = try await api.post("/api/teams/\(API.q(team["id"].str))/shared-context/draft", ["lines": .array(lines.map { JSON($0) })])
            var opened = team
            opened["sharedContext"] = draft["text"]
            editingSharedContext = opened
        } catch {
            fail(error, context: L.text("打开共享资料失败"))
        }
    }

    func saveMemory(_ memory: JSON, _ body: JSON) async -> Bool {
        do {
            _ = try await api.put("/api/memories/\(API.q(memory["id"].str))", body)
            await loadMemories(memory["team"].str)
            return true
        } catch {
            fail(error, context: L.text("保存记忆失败"))
            return false
        }
    }

    func deleteMemory(_ memory: JSON) async -> Bool {
        guard confirm(L.text("删除记忆「\(memory["title"].str)」？"), L.text("之后的任务不会再读到它。"), ok: L.text("删除")) else { return false }
        do {
            try await api.delete("/api/memories/\(API.q(memory["id"].str))")
            await loadMemories(memory["team"].str)
            return true
        } catch {
            fail(error)
            return false
        }
    }

    /// The versions of a memory, newest first (`GET /api/memories/{id}/history`): as it is now, and
    /// each earlier one with what ended it.
    func memoryHistory(_ id: String) async -> JSON? {
        try? await api.get("/api/memories/\(API.q(id))/history")
    }

    /// Put version `seq` of a memory back, or with none bring back a memory a consolidation took out.
    func restoreMemory(_ id: String, team: String, seq: Int? = nil) async -> Bool {
        do {
            _ = try await api.post("/api/memories/\(API.q(id))/restore", seq.map { ["seq": JSON($0)] } ?? [:])
            await loadMemories(team)
            return true
        } catch {
            fail(error, context: L.text("恢复记忆失败"))
            return false
        }
    }

    /// What consolidation `run` changed, memory by memory, and whether it can be undone
    /// (`GET /api/memories/consolidations/{solo}`); read when its page shows, and again when the team
    /// memory changes.
    func loadConsolidationChanges(_ run: String) async {
        if let r = try? await api.get("/api/memories/consolidations/\(API.q(run))"), consolidationChanges[run] != r { consolidationChanges[run] = r }
    }

    /// Undo consolidation `run`: the memories it changed that nobody changed since go back.
    func undoConsolidation(_ run: String) async {
        guard confirm(L.text("撤销这次整理？"), L.text("它改写的记忆回到整理之前，删掉的恢复，新写的移到「整理删掉的」。之后又被改过的记忆不动。"), ok: L.text("撤销")) else { return }
        do {
            let r = try await api.post("/api/memories/consolidations/\(API.q(run))/undo", [:])
            await loadConsolidationChanges(run)
            show(r["text"].str)
        } catch { fail(error) }
    }

    /// Consolidate a team's memories now, and open the consolidation.
    func consolidate(_ team: String) async {
        do {
            let r = try await api.post("/api/teams/\(API.q(team))/memories/consolidate", [:])
            await loadMemories(team)
            await loadRuns()
            open(.solo(r["solo"].str))
        } catch { fail(error) }
    }
}

/// What the app says about team memory, as the server words it (`GET /api/teams/{id}/memories`).
enum MemoryText {
    /// Who wrote a memory last and where (`source`), and when.
    static func source(_ m: JSON) -> String { "\(m["source"].str) · \(L.dateTime(m["updatedAt"].double ?? 0))" }

    /// What the server says beside a memory, one line each: what it rests on (said, checked or
    /// inferred), where it first came from, how often it was found, the files it rests on and how
    /// they are now, and whether its writer had read outside content. Empty lines are left out.
    static func facts(_ m: JSON) -> [String] {
        ["basisLabel", "origin", "usage", "refsLine", "externalLabel"].map { m[$0].str }.filter { !$0.isEmpty }
    }

    /// The colour of a memory's kind, as the server picks it (`kindTone`).
    static func tone(_ m: JSON) -> Tone { Tone(rawValue: m["kindTone"].str) ?? .gray }

    /// The colour of what a consolidation did to memory change `c`, as the server picks it (`tone`).
    static func didTone(_ c: JSON) -> Tone { c.tone(.blue) }
}
