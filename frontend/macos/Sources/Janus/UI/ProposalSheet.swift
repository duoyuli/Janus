import SwiftUI

/// The digital employees a chat proposed, for the person to save: each one with its duty and
/// instructions to read, ticked or not (new ones whose name is taken start unticked), and one agent
/// for the new ones. A change to a saved employee says what it changes and keeps that employee's
/// agent. Nothing is saved until they choose Create (Save); a new one never replaces anyone.
// @project-doc docs/domains/20261120-chats.md#proposed_employees
struct ProposalSheetView: View {
    let store: AppStore
    @Local private var open: Set<String> = []
    @Local private var creating = false

    private var sheet: AppStore.ProposalSheet? { store.proposalSheet }

    var body: some View {
        // Opened from an employee on the card: at that employee, being changed (the first one is
        // there already, under its group's title).
        let first = sheet?.proposal.groups.first?.employees.first
        let changes = sheet?.proposal.changes == true
        SheetLayout(title: changes ? L.text("创建或修改数字员工") : L.text("创建数字员工"),
                    subtitle: changes ? L.text("对话里提议的新数字员工和对已有的人的修改。看过指令，需要时改一改，勾选要的人；修改不动它原来的 Agent、模型和权限。")
                        : L.text("对话里提议的数字员工。看过指令，需要时改一改，勾选要的人，选好由哪个 Agent 来做。"),
                    opensAt: sheet?.focus.flatMap { $0 == first ? nil : AnyHashable($0) }) {
            VStack(alignment: .leading, spacing: 14) { list }
        } footer: {
            footer
        }
        .frame(minWidth: 640, idealWidth: 700, minHeight: 480, idealHeight: 640)
    }

    @ViewBuilder private var list: some View {
        if let error = sheet?.error { ProblemNote(problem: error, store: store) }
        let employees = sheet?.employees ?? []
        // The server's groups, in its order, each with its employees' numbers.
        ForEach(Array((sheet?.proposal.groups ?? []).enumerated()), id: \.offset) { _, g in
            VStack(alignment: .leading, spacing: 0) {
                Text(g.title).font(.headline).padding(.bottom, 6)
                ForEach(g.employees.compactMap { n in employees.first { $0.n == n } }, id: \.self) { proposed in row(proposed); Divider() }
            }
        }
    }

    private func row(_ proposed: NumberedEmployee) -> some View {
        let n = proposed.n
        let edit = sheet?.edits[n]
        let name = edit?.name ?? proposed.name
        let changed = edit.map { $0 != proposed.draft } ?? false
        return VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .top, spacing: 10) {
                Toggle(proposed.change == nil ? L.text("创建 \(name)") : L.text("修改 \(name)"), isOn: Binding(get: { sheet?.picked.contains(n) == true }, set: { if $0 { store.proposalSheet?.picked.insert(n) } else { store.proposalSheet?.picked.remove(n) } }))
                    .labelsHidden()
                Avatar(initials: proposed.initials, color: proposed.color, size: 26)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(name).fontWeight(.semibold)
                        if edit?.lead ?? proposed.lead { Pill(L.text("负责人"), .violet) }
                        if proposed.change != nil {
                            Pill(L.text("修改已有"), .green)
                        } else if edit == nil ? proposed.existing : store.employees.contains(where: { $0.name == name.trimmingCharacters(in: .whitespaces) }) {
                            // The server marks the proposed name; a name the person typed is looked up as they type it.
                            Pill(L.text("已有同名"), .amber)
                        }
                        if changed { Pill(L.text("已修改"), .blue) }
                    }
                    let duty = edit?.duty ?? proposed.duty
                    Text(duty.isEmpty ? L.text("没有写职责") : duty).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                    if let c = proposed.change {
                        Text(verbatim: c.summary).font(.caption).foregroundStyle(c.gone ? Tone.red.color : .secondary)
                    }
                }
                Spacer()
                if edit == nil {
                    Button(L.text("修改")) { store.proposalSheet?.edits[n] = proposed.draft }
                        .buttonStyle(.borderless)
                        .help(L.text("保存前改它的名字、职责、分组或指令"))
                    Button { if open.contains(n) { open.remove(n) } else { open.insert(n) } } label: {
                        HStack(spacing: 4) { Text(L.text("指令")); DisclosureChevron(open: open.contains(n)) }
                    }
                    .buttonStyle(.borderless)
                    .help(L.text("保存前看看它的指令"))
                } else {
                    Button(L.text("还原")) { store.proposalSheet?.edits[n] = nil }
                        .buttonStyle(.borderless)
                        .help(L.text("放弃你的改动，按提议的样子保存"))
                }
            }
            if edit != nil {
                editor(n)
            } else if open.contains(n) {
                // A change that gives other instructions shows them next to the ones it replaces.
                if let was = proposed.change?.wasPrompt {
                    Text(L.text("改成")).font(.caption).foregroundStyle(.secondary)
                    instructions(proposed.prompt)
                    Text(L.text("原来的指令")).font(.caption).foregroundStyle(.secondary)
                    instructions(was)
                } else {
                    instructions(proposed.prompt)
                }
            }
        }
        .padding(.vertical, 8)
        .id(n)
    }

    private func instructions(_ text: String) -> some View {
        ScrollView {
            Text(text).font(.callout).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(maxHeight: 220)
        .padding(10)
        .background(Color.soft, in: RoundedRectangle(cornerRadius: 8))
    }

    /// The fields of employee `n` as the person changes them; the server checks them on Create.
    private func editor(_ n: String) -> some View {
        func field(_ key: WritableKeyPath<EmployeeDraft, String>) -> Binding<String> {
            Binding(get: { store.proposalSheet?.edits[n]?[keyPath: key] ?? "" }, set: { store.proposalSheet?.edits[n]?[keyPath: key] = $0 })
        }
        return VStack(alignment: .leading, spacing: 8) {
            Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 8) {
                GridRow {
                    Text(L.text("名字")).foregroundStyle(.secondary)
                    TextField(L.text("名字"), text: field(\.name)).textFieldStyle(.roundedBorder)
                }
                GridRow {
                    Text(L.text("职责")).foregroundStyle(.secondary)
                    TextField(L.text("一句话说清它做什么"), text: field(\.duty)).textFieldStyle(.roundedBorder)
                }
                GridRow {
                    Text(L.text("分组")).foregroundStyle(.secondary)
                    TextField(L.text("不分组"), text: field(\.group)).textFieldStyle(.roundedBorder)
                }
                GridRow {
                    Color.clear.frame(width: 1, height: 1)
                    Toggle(L.text("可以担任负责人"), isOn: Binding(get: { store.proposalSheet?.edits[n]?.lead ?? false }, set: { store.proposalSheet?.edits[n]?.lead = $0 }))
                }
            }
            Text(L.text("指令")).foregroundStyle(.secondary)
            TextEditor(text: field(\.prompt))
                .font(.callout)
                .frame(minHeight: 160, maxHeight: 260)
                .padding(4)
                .background(Color.soft, in: RoundedRectangle(cornerRadius: 8))
        }
        .padding(10)
        .background(Color.primary.opacity(0.03), in: RoundedRectangle(cornerRadius: 8))
    }

    private var footer: some View {
        let picked = sheet?.picked.count ?? 0
        let changes = sheet?.proposal.changes == true
        return HStack(spacing: 10) {
            // Only new ones take the agent: a change keeps its employee's.
            if sheet?.proposal.creates == true {
                Text(L.text("由谁来做")).foregroundStyle(.secondary)
                Picker("Agent", selection: Binding(get: { sheet?.agent ?? "" }, set: { store.proposalSheet?.agent = $0 })) {
                    Text(L.text("稍后再选")).tag("")
                    ForEach(store.okAgents, id: \.self) { c in Text(c["name"].str).tag(c["id"].str) }
                }
                .labelsHidden()
                .frame(maxWidth: 200)
                .help(changes ? L.text("新的人都用这个 Agent 的默认模型和权限，之后可以逐个改") : L.text("这一批都用这个 Agent 的默认模型和权限，之后可以逐个改"))
            }
            SheetActions(primary: changes ? L.text("保存 \(picked) 位") : L.text("创建 \(picked) 位"), busy: creating, disabled: picked == 0,
                         help: picked == 0 ? (changes ? L.text("先勾选要保存的数字员工") : L.text("先勾选要创建的数字员工")) : "") {
                creating = true
                Task {
                    await store.createProposed()
                    creating = false
                }
            }
        }
    }
}

/// The digital employees a chat proposed, as a card in the conversation where they were proposed
/// (`Line::Proposal`): each one a click from being changed in the sheet, a change to a saved one
/// marked, and the buttons to save or decline them while the person has not acted; afterwards what
/// became of them, those created or changed a click from their editor.
// @project-doc docs/domains/20261120-chats.md#proposed_employees
struct ProposalCard: View {
    let run: RunModel
    let card: ProposalLine

    var body: some View {
        let open = card.state == .open
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: "person.crop.rectangle.stack").foregroundStyle(.secondary)
                Text(verbatim: card.title).font(.callout.weight(.semibold))
                if !card.status.isEmpty {
                    Text(verbatim: card.status).font(.caption).foregroundStyle(card.state == .created ? Tone.green.color : .secondary)
                }
            }
            VStack(alignment: .leading, spacing: 2) {
                ForEach(card.employees) { proposed in
                    Button { Task { await run.store.openProposal(run, card.proposal, edit: proposed.n) } } label: { employee(proposed, open: open) }
                        .buttonStyle(.plain)
                        .hoverable()
                        .disabled(!open)
                        .help(open ? L.text("点开修改 \(proposed.name)") : "")
                }
            }
            if open {
                HStack(spacing: 10) {
                    Spacer()
                    Button(L.text("不用了")) { Task { await run.store.declineProposal(run, proposal: card.proposal) } }
                    Button(card.employees.contains(where: \.change) ? L.text("查看并保存…") : L.text("查看并创建…")) {
                        Task { await run.store.openProposal(run, card.proposal) }
                    }
                    .buttonStyle(.primary)
                }
            } else if !(card.created + card.updated).isEmpty {
                HStack(spacing: 10) {
                    Text(L.text("在设置里打开")).font(.caption).foregroundStyle(.secondary)
                    ForEach(card.created + card.updated, id: \.id) { employee in
                        Button(employee.name) { Task { await run.store.editEmployee(id: employee.id) } }
                            .buttonStyle(.link).font(.caption)
                    }
                }
            }
        }
        .padding(12)
        .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
        .background(Color.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(open ? Color.accent.opacity(0.35) : Color.line))
    }

    private func employee(_ proposed: ProposalLine.Employee, open: Bool) -> some View {
        HStack(spacing: 10) {
            Avatar(initials: proposed.initials, color: proposed.color, size: 24)
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 6) {
                    Text(verbatim: proposed.name).fontWeight(.medium)
                    if proposed.lead { Pill(L.text("负责人"), .violet) }
                    if proposed.change { Pill(L.text("修改已有"), .green) }
                }
                if !proposed.duty.isEmpty { Text(verbatim: proposed.duty).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
            }
            Spacer(minLength: 8)
            if open { Image(systemName: "pencil").font(.caption).foregroundStyle(.tertiary) }
        }
        .padding(.vertical, 4)
        .padding(.horizontal, 6)
        .contentShape(Rectangle())
        .opacity(open ? 1 : 0.7)
    }
}
