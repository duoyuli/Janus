import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// A team memory: the memories its runs' agents keep for the runs after them, and their
/// consolidation (`/api/teams/{id}/memories`). Read when the team's page shows, and
/// again when the global stream says that team's memory changed.
// @project-doc docs/interfaces/20261216-http_api_solos.md#memories
@Observable @MainActor
package final class MemoryStore {
    let root: AppStore
    let api: API

    /// Each team memory whose page has shown (`loadMemories`): its memories and its
    /// consolidation, read again when the global stream says it changed.
    package var memories: [String: JSON] = [:]
    /// What each consolidation whose page has shown changed, memory by memory (`loadConsolidationChanges`),
    /// read again when the team memory changes.
    package var consolidationChanges: [String: JSON] = [:]
    /// The team page whose memory popover is open, if any, and whether it lists only the memories
    /// that need a look.
    package var memoryPanel: MemoryPanelPlace?
    /// A team memory's entry read or changed in the sheet.
    package var editingMemory: JSON? {
        get { root.sheet { if case .memory(let m) = $0 { m } else { nil } } }
        set { root.setSheet(newValue, AppSheet.memory) { if case .memory(let m) = $0 { m } else { nil } } }
    }

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    package func loadMemories(_ team: String) async {
        guard !team.isEmpty else { return }
        await root.refresh(self, \.memories[team], "/api/teams/\(API.q(team))/memories", context: L.text("读取团队记忆失败")) { $0 }
    }

    package func memoryList(of team: String) -> [JSON] { memories[team]?["memories"].array ?? [] }

    /// The person rewrites a memory; `false` when the server refused.
    func saveMemory(_ memory: JSON, _ body: JSON) async -> Bool {
        await root.mutate(.put, "/api/memories/\(API.q(memory["id"].str))", body, failed: L.text("保存记忆失败")) { await self.loadMemories(memory["team"].str) } != nil
    }

    func deleteMemory(_ memory: JSON) async -> Bool {
        guard confirm(L.text("删除记忆「\(memory["title"].str)」？"), L.text("之后的任务不会再读到它。"), ok: L.text("删除")) else { return false }
        return await root.mutate(.delete, "/api/memories/\(API.q(memory["id"].str))") { await self.loadMemories(memory["team"].str) } != nil
    }

    /// The versions of a memory, newest first (`GET /api/memories/{id}/history`): as it is now, and
    /// each earlier one with what ended it.
    func memoryHistory(_ id: String) async throws -> JSON {
        try await api.get("/api/memories/\(API.q(id))/history")
    }

    /// Put version `seq` of a memory back, or with none bring back a memory a consolidation took out.
    func restoreMemory(_ id: String, team: String, seq: Int? = nil) async -> Bool {
        await root.mutate(.post, "/api/memories/\(API.q(id))/restore", seq.map { ["seq": JSON($0)] } ?? [:], failed: L.text("恢复记忆失败")) { await self.loadMemories(team) } != nil
    }

    /// What consolidation `run` changed, memory by memory, and whether it can be undone
    /// (`GET /api/memories/consolidations/{solo}`); read when its page shows, and again when the team
    /// memory changes.
    func loadConsolidationChanges(_ run: String) async {
        await root.refresh(self, \.consolidationChanges[run], "/api/memories/consolidations/\(API.q(run))", context: L.text("读取整理的改动失败")) { $0 }
    }

    /// Undo consolidation `run`: the memories it changed that nobody changed since go back.
    func undoConsolidation(_ run: String) async {
        guard confirm(L.text("撤销这次整理？"), L.text("它改写的记忆回到整理之前，删掉的恢复，新写的移到「整理删掉的」。之后又被改过的记忆不动。"), ok: L.text("撤销")) else { return }
        if let r = await root.mutate(.post, "/api/memories/consolidations/\(API.q(run))/undo", then: { await self.loadConsolidationChanges(run) }) { root.show(r["text"].str) }
    }

    /// Consolidate a team's memories now, and open the consolidation.
    package func consolidate(_ team: String) async {
        do {
            let r = try await api.post("/api/teams/\(API.q(team))/memories/consolidate", [:])
            await loadMemories(team)
            await root.loadRuns()
            root.open(.solo(r["solo"].str))
        } catch { root.fail(error) }
    }
}

extension MemoryStore: StreamListener {
    /// A team memory changed: read it again if its page has shown, and what each consolidation
    /// shown changed.
    package func heard(_ notice: StreamNotice) async {
        guard case .memory(let team) = notice else { return }
        if memories[team] != nil { await loadMemories(team) }
        for run in consolidationChanges.keys { await loadConsolidationChanges(run) }
    }

    package func readAll() async {
        for team in memories.keys { await loadMemories(team) }
        for run in consolidationChanges.keys { await loadConsolidationChanges(run) }
    }
}

/// What the app says about team memory, as the server words it (`GET /api/teams/{id}/memories`).
package enum MemoryText {
    /// Who wrote a memory last and where (`source`), and when.
    package static func source(_ m: JSON) -> String { "\(m["source"].str) · \(L.dateTime(m["updatedAt"].double ?? 0))" }

    /// What the server says beside a memory, one line each: what it rests on (said, checked or
    /// inferred), where it first came from, how often it was found, the files it rests on and how
    /// they are now, and whether its writer had read outside content. Empty lines are left out.
    package static func facts(_ m: JSON) -> [String] {
        ["basisLabel", "origin", "usage", "refsLine", "externalLabel"].map { m[$0].str }.filter { !$0.isEmpty }
    }

    /// Whether a memory needs a look, as the server judges it: the server words why
    /// (`attentionLabel`) only for one that does.
    package static func needsAttention(_ m: JSON) -> Bool { !m["attentionLabel"].str.isEmpty }

    /// The colour of why a memory needs a look, as the server picks it (`attentionTone`).
    package static func attentionTone(_ m: JSON) -> Tone { Tone(rawValue: m["attentionTone"].str) ?? .gray }

    /// The colour of a memory's kind, as the server picks it (`kindTone`).
    package static func tone(_ m: JSON) -> Tone { Tone(rawValue: m["kindTone"].str) ?? .gray }

    /// The colour of what a consolidation did to memory change `c`, as the server picks it (`tone`).
    package static func didTone(_ c: JSON) -> Tone { c.tone(.blue) }
}

/// The team page whose memory popover is open, and whether it lists only the memories that need a look.
package struct MemoryPanelPlace: Equatable {
    package let team: String
    package var onlyAttention = false

    package init(team: String, onlyAttention: Bool = false) {
        self.team = team
        self.onlyAttention = onlyAttention
    }
}
