import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The digital employees a chat proposed, for the person to save: each one with its duty and
/// instructions to read, ticked or not (new ones whose name is taken start unticked), and one agent
/// for the new ones. A change to a saved employee says what it changes and keeps that employee's
/// agent. Nothing is saved until they choose Create (Save); a new one never replaces anyone.
package struct ProposalSheetView: View {
    let store: AppStore
    @Local private var open: Set<String> = []
    @Local private var creating = false

    package init(store: AppStore) {
        self.store = store
    }

    private var sheet: AppStore.ProposalSheet? { store.proposalSheet }

    package var body: some View {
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
        let employees = sheet?.employees ?? []
        // The server's groups, in its order, each with its employees' numbers.
        ForEach(Array((sheet?.proposal.groups ?? []).enumerated()), id: \.offset) { _, g in
            VStack(alignment: .leading, spacing: 0) {
                Text(g.title).font(.strong).padding(.bottom, 6)
                ForEach(g.employees.compactMap { n in employees.first { $0.n == n } }, id: \.self) { proposed in row(proposed); Color.line.frame(height: 1) }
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
                Face(proposed.person, size: 26)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(name).font(.strong)
                        if edit?.lead ?? proposed.lead { Tag(L.text("负责人")) }
                        if proposed.change != nil {
                            Tag(L.text("修改已有"))
                        } else if edit == nil ? proposed.existing : store.employees.contains(where: { $0.name == name.trimmingCharacters(in: .whitespaces) }) {
                            // The server marks the proposed name; a name the person typed is looked up as they type it.
                            Tag(L.text("已有同名"))
                        }
                        if changed { Tag(L.text("已修改")) }
                    }
                    let duty = edit?.duty ?? proposed.duty
                    Text(duty.isEmpty ? L.text("没有写职责") : duty).font(.note).foregroundStyle(Color.dim).lineLimit(2)
                    if let c = proposed.change {
                        Text(verbatim: c.summary).font(.note).foregroundStyle(c.gone ? Color.del : .dim)
                    }
                }
                Spacer()
                if edit == nil {
                    Button(L.text("修改")) { store.proposalSheet?.edits[n] = proposed.draft }
                        .buttonStyle(.option)
                        .help(L.text("保存前改它的名字、职责、分组或指令"))
                    Button { if open.contains(n) { open.remove(n) } else { open.insert(n) } } label: {
                        HStack(spacing: 4) { Text(L.text("指令")); DisclosureChevron(open: open.contains(n)) }
                    }
                    .buttonStyle(.option)
                    .help(L.text("保存前看看它的指令"))
                } else {
                    Button(L.text("还原")) { store.proposalSheet?.edits[n] = nil }
                        .buttonStyle(.option)
                        .help(L.text("放弃你的改动，按提议的样子保存"))
                }
            }
            if edit != nil {
                editor(n)
            } else if open.contains(n) {
                // A change that gives other instructions shows them next to the ones it replaces.
                if let was = proposed.change?.wasPrompt {
                    Text(L.text("改成")).font(.note).foregroundStyle(Color.dim)
                    instructions(proposed.prompt)
                    Text(L.text("原来的指令")).font(.note).foregroundStyle(Color.dim)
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
            Text(text).font(.note).selectable().frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(maxHeight: 220)
        .padding(10)
        .background(Color.up2, in: RoundedRectangle(cornerRadius: Radius.control))
    }

    /// The fields of employee `n` as the person changes them; the server checks them on Create.
    private func editor(_ n: String) -> some View {
        func field(_ key: WritableKeyPath<EmployeeDraft, String>) -> Binding<String> {
            Binding(get: { store.proposalSheet?.edits[n]?[keyPath: key] ?? "" }, set: { store.proposalSheet?.edits[n]?[keyPath: key] = $0 })
        }
        return VStack(alignment: .leading, spacing: 12) {
            FormField(L.text("名字")) { TextField(L.text("名字"), text: field(\.name)).field() }
            FormField(L.text("职责")) { TextField(L.text("一句话说清它做什么"), text: field(\.duty)).field() }
            // One that always stays keeps its group.
            if sheet?.employees.first(where: { $0.n == n })?.change?.fixed != true {
                FormField(L.text("分组")) { TextField(L.text("不分组"), text: field(\.group)).field() }
            }
            // The switch draws no label of its own.
            FormField(label: L.text("可以担任负责人")) {
                Toggle(L.text("可以担任负责人"), isOn: Binding(get: { store.proposalSheet?.edits[n]?.lead ?? false }, set: { store.proposalSheet?.edits[n]?.lead = $0 }))
            } content: {}
            FormField(L.text("指令")) { TextArea(text: field(\.prompt), minHeight: 160, maxHeight: 260, label: L.text("指令")) }
        }
        .padding(.leading, 36)
    }

    private var footer: some View {
        let picked = sheet?.picked.count ?? 0
        let changes = sheet?.proposal.changes == true
        return HStack(spacing: 10) {
            // Only new ones take the agent: a change keeps its employee's.
            if sheet?.proposal.creates == true {
                Text(L.text("由谁来做")).foregroundStyle(Color.dim)
                let agent = store.okAgents.first { $0["id"].str == sheet?.agent }
                if let agent { AgentLogo(kind: agent["kind"].str, size: 16) }
                OptionMenu(agent?["name"].str ?? L.text("稍后再选"),
                           help: changes ? L.text("新的人都用这个 Agent 的默认模型和权限，之后可以逐个改") : L.text("这一批都用这个 Agent 的默认模型和权限，之后可以逐个改")) {
                    Button(L.text("稍后再选")) { store.proposalSheet?.agent = "" }
                    ForEach(store.okAgents, id: \.self) { c in Button(c["name"].str) { store.proposalSheet?.agent = c["id"].str } }
                }
            }
            SheetActions(primary: changes ? L.text("保存 \(picked) 位") : L.text("创建 \(picked) 位"), busy: creating, disabled: picked == 0,
                         help: picked == 0 ? (changes ? L.text("先勾选要保存的数字员工") : L.text("先勾选要创建的数字员工")) : "") {
                $creating.run {
                    await store.createProposed()
                }
            }
        }
    }
}
