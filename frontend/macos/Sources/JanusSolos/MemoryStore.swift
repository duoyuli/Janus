import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// A project's memory: what whoever works in it keeps for whoever does next, and its consolidation
/// (`/api/projects/{id}/memories`). Read when a page shows it, and again when the global stream says
/// that project's memory changed.
@Observable @MainActor
package final class MemoryStore {
    let root: AppStore
    let api: API

    /// Each project's memory that has shown (`loadMemories`): its memories and its consolidation,
    /// read again when the global stream says it changed.
    package var memories: [String: JSON] = [:]
    /// What each consolidation whose page has shown changed, memory by memory (`loadConsolidationChanges`),
    /// read again when the project's memory changes while its page shows.
    package var consolidationChanges: [String: JSON] = [:]
    /// Which memories the page lists, and the words they must have.
    package var filter = MemoryFilter()
    /// A project memory's entry read or changed in the sheet.
    package var editingMemory: JSON? {
        get { root.sheet { if case .memory(let m) = $0 { m } else { nil } } }
        set { root.setSheet(newValue, AppSheet.memory) { if case .memory(let m) = $0 { m } else { nil } } }
    }

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    package func loadMemories(_ project: String) async {
        guard !project.isEmpty else { return }
        await root.refresh(self, \.memories[project], "/api/projects/\(API.q(project))/memories", context: L.text("读取项目记忆失败")) { $0 }
    }

    package func memoryList(of project: String) -> [JSON] { memories[project]?["memories"].array ?? [] }

    /// The person rewrites a memory; `false` when the server refused.
    func saveMemory(_ memory: JSON, _ body: JSON) async -> Bool {
        await root.mutate(.put, "/api/memories/\(API.q(memory["id"].str))", body, failed: L.text("保存记忆失败")) { await self.loadMemories(memory["project"].str) } != nil
    }

    func deleteMemory(_ memory: JSON) async -> Bool {
        guard confirm(L.text("删除记忆「\(memory["title"].str)」？"), L.text("它和以前的版本一起删掉，找不回来，之后做事的人不会再读到。"), ok: L.text("删除")) else { return false }
        return await root.mutate(.delete, "/api/memories/\(API.q(memory["id"].str))") { await self.loadMemories(memory["project"].str) } != nil
    }

    /// Open the project's shared context with a memory added as a line, as the server writes it.
    func addToSharedContext(_ memory: JSON) async {
        await root.editSharedContext(of: memory["project"].str, adding: [memory["sharedContextLine"].str])
    }

    /// The versions of a memory, newest first (`GET /api/memories/{id}/history`): as it is now, and
    /// each earlier one with what ended it.
    func memoryHistory(_ id: String) async throws -> JSON {
        try await api.get("/api/memories/\(API.q(id))/history")
    }

    /// Put version `seq` of a memory back, or with none bring back a memory a consolidation took out.
    func restoreMemory(_ memory: JSON, seq: Int? = nil) async -> Bool {
        await root.mutate(.post, "/api/memories/\(API.q(memory["id"].str))/restore", seq.map { ["seq": JSON($0)] } ?? [:], failed: L.text("恢复记忆失败")) {
            await self.loadMemories(memory["project"].str)
        } != nil
    }

    /// What consolidation `run` changed, memory by memory, and whether it can be undone
    /// (`GET /api/memories/consolidations/{solo}`); read when its page shows, and again when the
    /// project's memory changes.
    func loadConsolidationChanges(_ run: String) async {
        await root.refresh(self, \.consolidationChanges[run], "/api/memories/consolidations/\(API.q(run))", context: L.text("读取整理的改动失败")) { $0 }
    }

    /// Undo consolidation `run`: the memories it changed that nobody changed since go back.
    func undoConsolidation(_ run: String) async {
        guard confirm(L.text("撤销这次整理？"), L.text("它改写的记忆回到整理之前，删掉的恢复，新写的移到「整理删掉的」。之后又被改过的记忆不动。"), ok: L.text("撤销")) else { return }
        if let r = await root.mutate(.post, "/api/memories/consolidations/\(API.q(run))/undo", then: { await self.loadConsolidationChanges(run) }) { root.show(r["text"].str) }
    }

    /// Consolidate a project's memory now.
    package func consolidate(_ project: String) async {
        await root.mutate(.post, "/api/projects/\(API.q(project))/memories/consolidate", failed: L.text("开始整理失败")) { await self.loadMemories(project) }
    }
}

extension MemoryStore: StreamListener {
    /// A project's memory changed: read it again if it has shown, and what the consolidation on
    /// screen changed.
    package func heard(_ notices: [StreamNotice]) async {
        let changed = Set(notices.compactMap { if case .memory(let project) = $0 { project } else { nil } })
        guard !changed.isEmpty else { return }
        for project in known where changed.contains(project) { await loadMemories(project) }
        await readShownConsolidation()
    }

    package func readAll() async {
        for project in known { await loadMemories(project) }
        await readShownConsolidation()
    }

    /// The projects whose memory has shown and that are still there: one deleted since has none to read.
    private var known: [String] { memories.keys.filter { root.project($0) != nil } }

    /// The consolidation on screen: another is read when its page shows, and may be deleted by now.
    private func readShownConsolidation() async {
        if let run = root.run?.id, consolidationChanges[run] != nil { await loadConsolidationChanges(run) }
    }
}

/// Which of a project's memories the page lists: all, the ones that need checking, or those of a
/// kind, with every word typed in the search in them.
package struct MemoryFilter: Equatable {
    package enum Part: Hashable { case all, attention, kind(String) }

    package var part = Part.all
    package var query = ""

    package init(part: Part = .all, query: String = "") {
        self.part = part
        self.query = query
    }

    package func listed(_ memories: [JSON]) -> [JSON] {
        let words = query.split(whereSeparator: \.isWhitespace)
        return memories.filter { m in
            let there = switch part {
            case .all: true
            case .attention: MemoryText.needsAttention(m)
            case .kind(let kind): m["kind"].str == kind
            }
            return there && words.allSatisfy { w in ["title", "hook", "body"].contains { m[$0].str.localizedCaseInsensitiveContains(w) } }
        }
    }
}

/// What the app says about a project's memory, as the server words it (`GET /api/projects/{id}/memories`).
package enum MemoryText {
    /// Who wrote a memory last and where (`source`), and when.
    package static func source(_ m: JSON) -> String { "\(m["source"].str) · \(L.dateTime(m["updatedAt"].double ?? 0))" }

    /// What the server says beside a memory, one line each: what it rests on (said, checked or
    /// inferred), where it first came from, how often it was found, the files it rests on and how
    /// they are now, and whether its writer had read outside content. Empty lines are left out.
    package static func facts(_ m: JSON) -> [String] {
        ["basisLabel", "origin", "usage", "refsLine", "externalLabel"].map { m[$0].str }.filter { !$0.isEmpty }
    }

    /// Whether a memory needs checking, as the server judges it: the server words why
    /// (`attentionLabel`) only for one that does.
    package static func needsAttention(_ m: JSON) -> Bool { !m["attentionLabel"].str.isEmpty }
}
