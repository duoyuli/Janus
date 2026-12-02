import SwiftUI

/// The digital employees a chat proposed, for the person to create: each one with its duty and
/// instructions to read, ticked or not (those whose name is taken start unticked), and one agent
/// for the whole batch. Nothing is saved until they choose Create; creating never replaces anyone.
// @project-doc docs/domains/20261120-chats.md#proposed_employees
struct ProposalSheetView: View {
    let store: AppStore
    @Local private var open: Set<String> = []
    @Local private var creating = false

    private var sheet: AppStore.ProposalSheet? { store.proposalSheet }

    var body: some View {
        // Opened from an employee on the card: at that employee, being changed (the first one is
        // there already, under its group's title).
        let first = sheet?.proposal.groups.first?.roles.first
        SheetLayout(title: L.text("创建数字员工"), subtitle: L.text("对话里提议的数字员工。看过指令，需要时改一改，勾选要的人，选好由哪个 Agent 来做。"),
                    opensAt: sheet?.focus.flatMap { $0 == first ? nil : AnyHashable($0) }) {
            VStack(alignment: .leading, spacing: 14) { list }
        } footer: {
            footer
        }
        .frame(minWidth: 640, idealWidth: 700, minHeight: 480, idealHeight: 640)
    }

    @ViewBuilder private var list: some View {
        if let error = sheet?.error { Note(text: error, tone: .red) }
        let roles = sheet?.roles ?? []
        // The server's groups, in its order, each with its employees' numbers.
        ForEach(Array((sheet?.proposal.groups ?? []).enumerated()), id: \.offset) { _, g in
            VStack(alignment: .leading, spacing: 0) {
                Text(g.title).font(.headline).padding(.bottom, 6)
                ForEach(g.roles.compactMap { n in roles.first { $0.n == n } }, id: \.self) { r in row(r); Divider() }
            }
        }
    }

    private func row(_ r: ProposedRole) -> some View {
        let n = r.n
        let edit = sheet?.edits[n]
        let name = edit?.name ?? r.name
        let changed = edit.map { $0 != r.draft } ?? false
        return VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .top, spacing: 10) {
                Toggle(L.text("创建 \(name)"), isOn: Binding(get: { sheet?.picked.contains(n) == true }, set: { if $0 { store.proposalSheet?.picked.insert(n) } else { store.proposalSheet?.picked.remove(n) } }))
                    .labelsHidden()
                Avatar(initials: r.initials, color: r.color, size: 26)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(name).fontWeight(.semibold)
                        if edit?.lead ?? r.lead { Pill(L.text("负责人"), .violet) }
                        // The server marks the proposed name; a name the person typed is looked up as they type it.
                        if edit == nil ? r.existing : store.roles.contains(where: { $0.name == name.trimmingCharacters(in: .whitespaces) }) {
                            Pill(L.text("已有同名"), .amber)
                        }
                        if changed { Pill(L.text("已修改"), .blue) }
                    }
                    let desc = edit?.desc ?? r.desc
                    Text(desc.isEmpty ? L.text("没有写职责") : desc).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                }
                Spacer()
                if edit == nil {
                    Button(L.text("修改")) { store.proposalSheet?.edits[n] = r.draft }
                        .buttonStyle(.borderless)
                        .help(L.text("创建前改它的名字、职责、分组或指令"))
                    Button { if open.contains(n) { open.remove(n) } else { open.insert(n) } } label: {
                        HStack(spacing: 4) { Text(L.text("指令")); DisclosureChevron(open: open.contains(n)) }
                    }
                    .buttonStyle(.borderless)
                    .help(L.text("创建前看看它的指令"))
                } else {
                    Button(L.text("还原")) { store.proposalSheet?.edits[n] = nil }
                        .buttonStyle(.borderless)
                        .help(L.text("放弃修改，按提议的样子创建"))
                }
            }
            if edit != nil {
                editor(n)
            } else if open.contains(n) {
                ScrollView {
                    Text(r.prompt).font(.callout).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(maxHeight: 220)
                .padding(10)
                .background(Color.soft, in: RoundedRectangle(cornerRadius: 8))
            }
        }
        .padding(.vertical, 8)
        .id(n)
    }

    /// The fields of employee `n` as the person changes them; the server checks them on Create.
    private func editor(_ n: String) -> some View {
        func field(_ key: WritableKeyPath<RoleDraft, String>) -> Binding<String> {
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
                    TextField(L.text("一句话说清它做什么"), text: field(\.desc)).textFieldStyle(.roundedBorder)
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
        return HStack(spacing: 10) {
            Text(L.text("由谁来做")).foregroundStyle(.secondary)
            Picker("Agent", selection: Binding(get: { sheet?.connection ?? "" }, set: { store.proposalSheet?.connection = $0 })) {
                Text(L.text("稍后再选")).tag("")
                ForEach(store.okConnections, id: \.self) { c in Text(c["name"].str).tag(c["id"].str) }
            }
            .labelsHidden()
            .frame(maxWidth: 200)
            .help(L.text("这一批都用这个 Agent 的默认模型和权限，之后可以逐个改"))
            SheetActions(primary: L.text("创建 \(picked) 位"), busy: creating, disabled: picked == 0, help: picked == 0 ? L.text("先勾选要创建的数字员工") : "") {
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
/// (`Line::Proposal`): each one a click from being changed in the sheet, and the buttons to create
/// or decline them while the person has not acted; afterwards what became of them, those created
/// a click from their editor.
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
                ForEach(card.roles) { r in
                    Button { Task { await run.store.openProposal(run, card.proposal, edit: r.n) } } label: { employee(r, open: open) }
                        .buttonStyle(.plain)
                        .hoverable()
                        .disabled(!open)
                        .help(open ? L.text("点开修改 \(r.name)") : "")
                }
            }
            if open {
                HStack(spacing: 10) {
                    Spacer()
                    Button(L.text("不用了")) { Task { await run.store.declineProposal(run, proposal: card.proposal) } }
                    Button(L.text("查看并创建…")) { Task { await run.store.openProposal(run, card.proposal) } }.buttonStyle(.primary)
                }
            } else if !card.created.isEmpty {
                HStack(spacing: 10) {
                    Text(L.text("在设置里打开")).font(.caption).foregroundStyle(.secondary)
                    ForEach(card.created, id: \.id) { r in
                        Button(r.name) { Task { await run.store.editRole(id: r.id) } }
                            .buttonStyle(.link).font(.caption)
                    }
                }
            }
        }
        .padding(12)
        .frame(maxWidth: ChatRhythm.reading, alignment: .leading)
        .background(Color.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(open ? Color.accent.opacity(0.35) : Color.line))
    }

    private func employee(_ r: ProposalLine.Employee, open: Bool) -> some View {
        HStack(spacing: 10) {
            Avatar(initials: r.initials, color: r.color, size: 24)
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 6) {
                    Text(verbatim: r.name).fontWeight(.medium)
                    if r.lead { Pill(L.text("负责人"), .violet) }
                }
                if !r.desc.isEmpty { Text(verbatim: r.desc).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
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
