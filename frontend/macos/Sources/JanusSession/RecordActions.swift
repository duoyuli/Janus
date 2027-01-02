import AppKit
import JanusBase
import JanusDesign
import JanusState
import JanusWire

// What the bar's menu and the 「任务」 menu do to the whole record.

extension RecordModel {
    package func togglePause() async {
        await act(state.run.paused ? .resume : .pause)
    }

    /// The delivery under review as text, as the server writes it: the conclusion, what needs
    /// looking at, where the result is, each subtask's numbers, and the report.
    package func copySummary() {
        guard let text = state.page.summary else { return }
        store.services.effects.copy(text)
        store.show(L.text("已复制交付摘要"))
    }

    package func exportLog() {
        let p = NSSavePanel()
        p.nameFieldStringValue = "janus-\(id).jsonl"
        guard p.runModal() == .OK, let url = p.url else { return }
        Task {
            do {
                let text = try await exported()
                try text.write(to: url, atomically: true, encoding: .utf8)
                store.show(L.text("已导出 \(url.lastPathComponent)"))
            } catch { store.fail(error) }
        }
    }

    /// Deletes it with everything Janus kept for it, as the server allows, once the person said so.
    package func delete() async {
        await store.deleteRecord(id, owner: owner, title: shown.title, project: projectName, allowed: state.allowed.answers["delete"] ?? .null)
    }

    /// Its project's name, also of one removed long ago; nil for a temporary chat.
    package var projectName: String? {
        projectId.isEmpty ? nil : store.project(projectId)?.name ?? runJSON["snapshot"]["project"]["name"].str
    }

    /// Those still working on it, the lead first, as the snapshot has them.
    package var present: [Who] {
        let left = Set(state.members.filter(\.left).map(\.id))
        return members.map { $0["id"].str }.filter { !left.contains($0) }.map(who)
    }

    /// Those on it as a team to add to or change: who each was made from, as many as work at once.
    /// A queued task has nobody yet: it is the team its start will make.
    package var crewNow: Crew? {
        if members.isEmpty { return JanusWire.Who(runJSON["snapshot"]["who"]).flatMap(store.crew) }
        var crew = Crew(lead: nil, seats: [])
        for w in present {
            // One moved to another Agent for want of quota is still who they were.
            let agent = w.m["ownAgent"].string ?? w.m["agent"].str
            let one: One = w.employee.isEmpty ? .agent(agent) : .employee(w.employee)
            if w.m["lead"].truthy { crew.lead = one }
            if let i = crew.seats.firstIndex(where: { $0.who == one }) { crew.seats[i].clones += 1 }
            else { crew.seats.append(Seat(who: one, job: w.employee.isEmpty && !isChat ? w.duty : "")) }
        }
        return crew
    }
}

/// Stops a piece of work handed out, once the person said so: a chat's turn, or a team's whole task.
@MainActor
func stopWork(_ ref: RecordRef, told who: String, from run: RecordModel) {
    guard let action = run.store.stopping(ref, told: who) else { return }
    Task { await run.act(action, to: ref) }
}

extension AppStore {
    /// What stops `ref`, once the person said so; `who` handed it out and hears of it.
    func stopping(_ ref: RecordRef, told who: String) -> RunAction? {
        let team = ref.owner == .run
        let said = team ? L.text("所有会话都会结束，已有改动保留。停了就不能再继续。") : L.text("改到一半的内容留着，\(who)会知道它停了。")
        guard services.effects.ask(question(L.text("停下「\(ref.title)」？"), said, ok: L.text("停止"))) else { return nil }
        return team ? .cancel : .interrupt(.member("lead"))
    }

    /// Stops `ref` from a page that is no record's: `then` reads that page again.
    package func stopWork(_ ref: RecordRef, told who: String, then: @escaping @MainActor () async -> Void) {
        guard let action = stopping(ref, told: who) else { return }
        var body = action.body
        body["commandId"] = JSON(UUID().uuidString)
        Task { await mutate(.post, "\(ref.owner.path(ref.id))/actions", body, then: then) }
    }
}

/// 「停止」, once the person said so.
@MainActor
package func cancelRun(_ run: RecordModel) {
    if confirm(L.text("停止这个任务？"), L.text("所有会话都会结束，已有改动保留。停了就不能再继续。"), ok: L.text("停止")) { Task { await run.act(.cancel) } }
}
