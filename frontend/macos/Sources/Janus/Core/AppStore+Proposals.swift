import Foundation

/// What 招聘顾问 proposes in a chat: the sheet the person creates the digital employees from.
extension AppStore {
    /// The sheet for a chat's proposal: the proposal as the server gave it, which employees are
    /// ticked (by number), the person's changes to some of them (`edits`, by number) and the agent
    /// they will run on.
    struct ProposalSheet {
        var chat: String
        var proposal: Proposal
        var agent: String
        var picked: Set<String> = []
        var edits: [String: EmployeeDraft] = [:]
        /// The employee the person clicked on its card: the sheet opens on it, being changed.
        var focus: String?
        var error: Problem?
        var employees: [NumberedEmployee] { proposal.employees }
    }

    /// Open the sheet on proposal `proposal` (its event's seq) of chat `run`, as the server has it
    /// now; new ones whose name is taken, and changes to employees deleted since, start unticked. `edit`: the employee clicked on the card,
    /// opened to be changed. A proposal already acted on or replaced since the card was drawn does
    /// not open, nor does a click overtaken by a later one. A sheet closed before Create comes back
    /// as it was left, while the proposal is the same.
    // @project-doc docs/domains/20261120-chats.md#proposed_employees
    func openProposal(_ run: RunModel, _ proposal: Int, edit: String? = nil) async {
        proposalAsks += 1
        let ask = proposalAsks
        let j: JSON
        do { j = try await api.get("/api/chats/\(API.q(run.id))/proposal") } catch {
            // Not read: say why, not that it was taken care of.
            if ask == proposalAsks { fail(error, context: L.text("打不开这一批数字员工")) { await self.openProposal(run, proposal, edit: edit) } }
            return
        }
        guard ask == proposalAsks, self.run?.id == run.id else { return }
        guard let p = Proposal(j), p.id.int == proposal else {
            show(L.text("这一批数字员工已经处理过，或者被新的一批替换了"))
            return
        }
        let kept = proposalDrafts[run.id].flatMap { $0.proposal.id == p.id ? $0 : nil }
        var sheet = kept
            ?? ProposalSheet(chat: run.id, proposal: p, agent: okAgents.first?["id"].str ?? "",
                             picked: Set(p.employees.filter { !$0.existing && $0.change?.gone != true }.map(\.n)))
        sheet.proposal = p
        sheet.error = nil
        sheet.focus = edit
        if let edit, sheet.edits[edit] == nil, let proposed = p.employees.first(where: { $0.n == edit }) { sheet.edits[edit] = proposed.draft }
        proposalSheet = sheet
    }

    /// Close the sheet without creating anyone; what the person ticked and changed is kept for
    /// the next time it opens on the same proposal.
    func closeProposal() {
        if let sheet = proposalSheet { proposalDrafts[sheet.chat] = sheet }
        proposalSheet = nil
    }

    /// Whether `sheet` is still the one open: what comes back for it touches nothing else.
    private func showing(_ sheet: ProposalSheet) -> Bool {
        proposalSheet?.chat == sheet.chat && proposalSheet?.proposal.id == sheet.proposal.id
    }

    /// Drop chat `chat`'s kept sheet when it was for proposal `proposal`.
    private func forget(_ chat: String, _ proposal: JSON) {
        if proposalDrafts[chat]?.proposal.id == proposal { proposalDrafts[chat] = nil }
    }

    /// Save the ticked employees of the open proposal, with the person's changes: the new ones
    /// created, the changes made to the employees they name. Closes the sheet and says so when it
    /// worked. They stay out of the way: the person is in the chat.
    func createProposed() async {
        guard let sheet = proposalSheet else { return }
        let picks = JSON.array(sheet.employees.map(\.n).filter { sheet.picked.contains($0) }.map { JSON($0) })
        let edits = JSON.object(sheet.edits.mapValues(\.json))
        do {
            let made = try await api.post("/api/chats/\(API.q(sheet.chat))/proposal",
                                          ["proposal": sheet.proposal.id, "picks": picks, "edits": edits, "agent": JSON(sheet.agent)])
            forget(sheet.chat, sheet.proposal.id)
            if showing(sheet) { proposalSheet = nil }
            await loadSetup()
            let n = made.array.count
            show(sheet.proposal.changes ? L.text("已保存 \(n) 位数字员工，在「设置 › 数字员工」里可以改") : L.text("已创建 \(n) 位数字员工，在「设置 › 数字员工」里可以改"))
        } catch {
            if showing(sheet) { proposalSheet?.error = Problem.of(error) }
        }
    }

    /// Create none of proposal `proposal` (its event's seq) of chat `run`.
    func declineProposal(_ run: RunModel, proposal: Int) async {
        do {
            _ = try await api.post("/api/chats/\(API.q(run.id))/proposal/decline", ["proposal": JSON(proposal)])
            forget(run.id, JSON(proposal))
        } catch { fail(error) }
    }

    /// Open digital employee `id` in its editor, reading the settings first when this app has not
    /// seen it yet (made from another device's confirmation).
    func editEmployee(id: String) async {
        if employee(id) == nil { await loadSetup() }
        if let found = employee(id) { editEmployee(found.json) } else { show(L.text("找不到这位数字员工，可能已经删除")) }
    }

    /// The default digital employee who designs teams in a chat (`backend/src/assets/employees/recruiter.md`).
    static let recruiter = "recruiter"

    /// Talk with 招聘顾问 about the team to build; it proposes the digital employees it designs,
    /// which the chat shows for the person to create. Without an agent it opens the employee to
    /// pick one.
    func chatWithRecruiter() async {
        guard let recruiter = employee(Self.recruiter) else { return }
        if let why = recruiter.unavailable {
            show(why)
            editEmployee(recruiter.json)
            return
        }
        closeEmployeeEditor()
        await tryChat(employee: recruiter.id)
    }

    /// Whether adding a digital employee by hand (`draft`, the editor's) offers 招聘顾问 instead:
    /// only for a new one, while 招聘顾问 is still around.
    func offersRecruiter(_ draft: JSON) -> Bool {
        !draft["id"].truthy && employee(Self.recruiter) != nil
    }
}
