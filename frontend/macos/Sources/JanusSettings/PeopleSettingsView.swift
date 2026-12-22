import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// Settings › 数字员工和团队: who there is to do the work, and the teams kept to be used again. Two
/// halves of one page, switched at its top.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings_employees
struct PeopleSettingsView: View {
    let store: AppStore
    let agents: AgentsStore

    var body: some View {
        let shown = store.settingsPeople == .employees ? store.employee(store.settingsEmployee ?? "") ?? first : nil
        SettingsPage(L.text("数字员工和团队"), width: 1000) {
            switch store.settingsPeople {
            case .employees:
                if store.hasRecruiter {
                    Menu(L.text("找招聘顾问")) {
                        Button(L.text("聊聊要做的事，设计一组人")) { Task { await store.chatWithRecruiter() } }
                        Button(L.text("看看名单，该合并谁、归档谁")) { Task { await agents.askTidy() } }
                    }
                    .menuStyle(.button).buttonStyle(.line).menuIndicator(.hidden).fixedSize()
                    .controlSize(.small)
                }
                Button { store.newEmployee() } label: { Label(L.text("新建数字员工"), systemImage: "plus") }.buttonStyle(.fill).controlSize(.small)
            case .presets:
                Button { store.show(.preset(PresetDraft(crew: Crew(lead: nil, seats: [])))) } label: { Label(L.text("新建预设"), systemImage: "plus") }
                    .buttonStyle(.fill).controlSize(.small)
            }
        } content: {
            Segmented(AppStore.PeoplePane.allCases, selection: Bindable(store).settingsPeople, label: L.text("数字员工和团队")) { pane in
                switch pane {
                case .employees: L.text("数字员工 \(store.employees.count { !$0.archived })")
                case .presets: L.text("团队预设 \(store.presets.count)")
                }
            }
            .padding(.bottom, 22)
            switch store.settingsPeople {
            case .employees:
                TidyBox(store: store, agents: agents)
                if store.employees.isEmpty {
                    EmptyNote(L.text("还没有数字员工。先建一位能当负责人的，再加几位帮手。"))
                } else {
                    MasterDetail {
                        EmployeeList(store: store, agents: agents, shown: shown?.id)
                        if let shown { EmployeePage(store: store, agents: agents, employee: shown).id(shown.id) } else { Color.clear.frame(height: 1) }
                    }
                }
            case .presets: PresetList(store: store)
            }
        }
        .overlay(alignment: .bottom) {
            if let shown { UnsavedBar(agents: agents, edit: agents.edit(of: shown)) }
        }
        // What was typed stays while the records under it are read again.
        .onChange(of: store.employees, initial: true) { agents.followEmployees() }
        .task { await agents.loadTidy() }
    }

    /// Who shows before anyone is chosen: the first in the list.
    private var first: Employee? {
        store.employeeSections.lazy.compactMap { EmployeeList.byUse($0.employees).first }.first ?? store.employees.first
    }
}

/// What was changed of the one shown and is not saved: keeps it or lets it go. Saved by hand, not
/// as it is typed: each save is a version in its history.
private struct UnsavedBar: View {
    let agents: AgentsStore
    let edit: EmployeeEdit

    var body: some View {
        let unnamed = edit.draft["name"].str.trimmingCharacters(in: .whitespaces).isEmpty
        if edit.dirty {
            HStack(spacing: 8) {
                Text(unnamed ? L.text("名字还空着") : L.text("改了还没保存")).foregroundStyle(Color.dim).padding(.trailing, 12)
                Button(L.text("放弃")) { edit.settle() }.buttonStyle(.line)
                Button(edit.saving ? L.text("正在保存…") : L.text("保存")) { Task { _ = await agents.save(edit) } }
                    .buttonStyle(.primary)
                    .keyboardShortcut("s", modifiers: .command)
                    .disabled(edit.saving || unnamed)
            }
            .padding(.leading, 16).padding(.trailing, 8).padding(.vertical, 8)
            .box()
            .shadow(color: .black.opacity(0.18), radius: 12, y: 4)
            .padding(.bottom, 16)
        }
    }
}

// MARK: The list

/// Everyone, to find by name or by what they do: by group, those most at work lately first, the
/// archived ones last. A group's own menu renames it, puts it on one Agent or writes it to files.
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_groups
private struct EmployeeList: View {
    enum Filter: CaseIterable { case all, idle, spare }

    let store: AppStore
    let agents: AgentsStore
    let shown: String?
    @Local private var query = ""
    @Local private var filter = Filter.all
    /// The group being renamed, and its new name.
    @Local private var renaming: String?
    @Local private var newName = ""

    var body: some View {
        let sections = store.employeeSections.map { ($0.group, Self.byUse(found($0.employees))) }.filter { !$0.1.isEmpty }
        let archived = filter == .all ? found(store.employees.filter(\.archived)) : []
        VStack(alignment: .leading, spacing: 0) {
            TextField(L.text("找人：名字或职责"), text: $query).field().accessibilityLabel(L.text("找人"))
            Segmented(Filter.allCases, selection: $filter, label: L.text("看哪些人")) { f in
                switch f {
                case .all: L.text("全部")
                case .idle: L.text("闲着")
                case .spare: L.text("没编队")
                }
            }
            .help(L.text("闲着：用过，但最近 30 天没有。没编队：不在任何团队预设里"))
            .padding(.top, 8)
            ForEach(sections, id: \.0) { group, members in
                heading(AppStore.groupTitle(group)) { menu(group) }
                ForEach(members) { row($0) }
            }
            if !archived.isEmpty {
                heading(L.text("已归档")) { EmptyView() }
                ForEach(archived) { row($0) }
            }
            if sections.isEmpty && archived.isEmpty { EmptyNote(L.text("没有这样的人。")).padding(.vertical, 9) }
        }
        .alert(L.text("重命名分组"), isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField(L.text("分组名"), text: $newName)
            Button(L.text("取消"), role: .cancel) { renaming = nil }
            Button(L.text("重命名")) {
                if let from = renaming { Task { await agents.renameEmployeeGroup(from, to: newName) } }
                renaming = nil
            }
        }
    }

    /// Those most at work lately first.
    static func byUse(_ employees: [Employee]) -> [Employee] {
        employees.enumerated().sorted { a, b in
            let (x, y) = (a.element.json["usage"]["runs30"].int ?? 0, b.element.json["usage"]["runs30"].int ?? 0)
            return x == y ? a.offset < b.offset : x > y
        }.map(\.element)
    }

    private func found(_ employees: [Employee]) -> [Employee] {
        let q = query.trimmingCharacters(in: .whitespaces)
        return employees.filter { e in
            let kept = switch filter {
            case .all: true
            case .idle: e.json["usage"]["idle"].truthy
            case .spare: e.presets.isEmpty
            }
            return kept && (q.isEmpty || e.name.localizedCaseInsensitiveContains(q) || e.duty.localizedCaseInsensitiveContains(q))
        }
    }

    private func heading(_ title: String, @ViewBuilder _ trail: () -> some View) -> some View {
        HStack {
            Text(title).font(.note).foregroundStyle(Color.faint).accessibilityAddTraits(.isHeader)
            Spacer()
            trail()
        }
        .frame(minHeight: 26).padding(.top, 8)
    }

    private func row(_ employee: Employee) -> some View {
        let on = employee.id == shown, dirty = agents.edit(of: employee).dirty
        return Button { store.settingsEmployee = employee.id } label: {
            HStack(spacing: 10) {
                Face(employee.person, size: 24).opacity(employee.archived ? 0.5 : 1)
                VStack(alignment: .leading, spacing: 0) {
                    Text(employee.name).lineLimit(1)
                    if dirty { Text(L.text("没保存")).font(.note).foregroundStyle(Color.you) }
                    else if !employee.archived { Text(employee.json["usage"]["last"].str).font(.note).foregroundStyle(Color.faint).lineLimit(1) }
                }
                Spacer(minLength: 4)
                if employee.lead && !employee.archived { Tag(L.text("负责人")) }
            }
            .foregroundStyle(employee.archived ? Color.faint : .ink)
            .padding(.horizontal, 9).padding(.vertical, 6)
            .background(on ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        // The ground goes a little past the face and the words, which stay on the page's line.
        .padding(.horizontal, -9)
        .help(employee.duty)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func menu(_ group: String) -> some View {
        MoreMenu(label: L.text("\(AppStore.groupTitle(group)) 的整组操作")) {
            Menu(L.text("整组改用 Agent")) {
                ForEach(store.agents, id: \.self) { agent in
                    Button(agent["name"].str) { Task { await agents.bindEmployeeGroup(group, agent: agent["id"].str) } }
                }
            }
            .disabled(store.agents.isEmpty)
            if !group.isEmpty {
                Button(L.text("重命名…")) { newName = group; renaming = group }
                Button(L.text("导出为文件…")) { Task { await agents.exportEmployeeGroup(group) } }
            }
        }
        .atRowEnd()
    }
}

// MARK: One of them

/// The digital employee chosen: who they are and how much they do, then the form, or their
/// versions in its place. An archived one only says so, and can come back.
private struct EmployeePage: View {
    let store: AppStore
    let agents: AgentsStore
    let employee: Employee

    var body: some View {
        let edit = agents.edit(of: employee), history = agents.employeeHistory
        VStack(alignment: .leading, spacing: 16) {
            head(edit, history)
            if history.shown {
                EmployeeHistoryView(store: store, agents: agents, edit: edit)
            } else if employee.archived {
                Intro(L.text("归档后不再出现在选人的名单里，做过的事和历史版本都在，随时能恢复。"))
            } else {
                facts
                EmployeeForm(store: store, agents: agents, edit: edit) { store.settingsEmployee = $0 }
            }
        }
        .task { await agents.openEmployee(employee.id) }
        // Saved, or changed by someone else: another version.
        .onChange(of: employee.json) { Task { await agents.loadEmployeeHistory(employee.id) } }
    }

    private func head(_ edit: EmployeeEdit, _ history: EmployeeHistory) -> some View {
        HStack(spacing: 14) {
            if employee.archived { Face(employee.person, size: 48).opacity(0.6) } else { EditedFace(store: store, agents: agents, edit: edit, size: 48) }
            VStack(alignment: .leading, spacing: 2) {
                Text(employee.name).font(.ui(20, .semibold)).lineLimit(1)
                HStack(spacing: 0) {
                    // Every save kept a version: what each changed, and putting one back.
                    if let now = history.list.value?["versions"].array.first { Text(L.text("\(now["title"].str)，")) }
                    if history.shown {
                        Button(L.text("返回编辑")) { agents.employeeHistory.shown = false }.buttonStyle(.textLink)
                    } else {
                        Button(L.text("历史版本")) { Task { await agents.showEmployeeHistory(employee.id) } }.buttonStyle(.textLink)
                    }
                }
                .foregroundStyle(Color.faint)
            }
            Spacer(minLength: 8)
            if employee.archived {
                Button(L.text("恢复")) { Task { await agents.archive(employee.id, false) } }.buttonStyle(.primary)
            } else {
                Button(L.text("试聊")) { Task { await store.startsWork?.chat(with: .employee(employee.id)) } }
                    .buttonStyle(.line)
                    .disabled(employee.unavailable != nil)
                    .help(employee.unavailable ?? L.text("和 \(employee.name) 开一个对话试试"))
                Button(L.text("归档")) { Task { await agents.archive(employee.id, true) } }
                    .buttonStyle(.line)
                    .help(L.text("不再出现在选人的名单里，随时能恢复"))
            }
            MoreMenu(label: L.text("\(employee.name) 的更多操作")) {
                Button(L.text("导出为文件…")) { Task { await agents.exportEmployee(employee) } }
                Divider()
                Button(L.text("删除…"), role: .destructive) { remove() }
            }
            .atRowEnd()
        }
    }

    private var facts: some View {
        Facts {
            Fact(L.text("用量"), employee.usageLine)
            // How its subtasks went lately, once it did any.
            if let line = store.employeeStats["employees"][employee.id]["line"].string, !line.isEmpty { Fact(L.text("子任务"), line) }
            Fact(L.text("在哪些预设")) {
                if employee.presets.isEmpty { Text(L.text("没有")) } else {
                    FlowLayout(spacing: 12) {
                        ForEach(employee.presets, id: \.["id"].str) { p in
                            Button(p["name"].str) { if let preset = store.preset(p["id"].str) { store.show(.preset(PresetDraft(preset))) } }.buttonStyle(.textLink)
                        }
                    }
                }
            }
            if let why = employee.unavailable { Fact(L.text("现在")) { Text(why).foregroundStyle(Color.you) } }
        }
    }

    private func remove() {
        guard confirm(L.text("删除「\(employee.name)」？"), L.text("历史版本也会删掉，找不回来。只是不常用的话，归档就行。"), ok: L.text("删除")) else { return }
        Task {
            do { try await store.delete(.employees, employee.id) } catch { store.fail(error) }
        }
    }
}

extension PresetDraft {
    /// The preset `p` as its sheet opens on it.
    init(_ p: Preset) { self.init(id: p.id, name: p.name, crew: p.crew) }
}

// MARK: What 招聘顾问 suggests

/// The list tidied up: what 招聘顾问 suggests to merge and to archive, each to accept or let go.
/// Nothing happens to anyone without a click here.
// @project-doc docs/domains/20261031-agents_and_employees.md#tidy
private struct TidyBox: View {
    let store: AppStore
    let agents: AgentsStore
    @Local private var open = false

    var body: some View {
        let suggestions = agents.tidy["suggestions"].array
        if !suggestions.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 12) {
                    TwoLines(agents.tidy["title"].str, agents.tidy["line"].str, strong: true)
                    Spacer(minLength: 0)
                    Button(open ? L.text("收起") : L.text("看建议")) { open.toggle() }.buttonStyle(.line).controlSize(.small)
                }
                if open {
                    VStack(spacing: 0) { ForEach(suggestions, id: \.["n"].int) { row($0) } }.padding(.top, 12)
                }
            }
            .padding(.horizontal, 16).padding(.vertical, 14)
            .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
            .padding(.bottom, 26)
        }
    }

    private func row(_ s: JSON) -> some View {
        let faces = s["merge"]["from"].array + [s["merge"]["into"], s["archive"]["who"]].filter(\.exists)
        let n = s["n"].int ?? 0
        return Line {
            Faces(faces.map { Person(id: $0["id"].str, name: $0["name"].str, color: $0["color"].str, picture: !$0["avatar"].str.isEmpty) }, size: 24, most: 4)
        } content: {
            TwoLines(s["title"].str, s["why"].str)
        } trail: {
            HStack(spacing: 8) {
                Button(L.text("不用")) { Task { await agents.settleTidy(n, accept: false) } }.buttonStyle(.line)
                Button(s["action"].str) {
                    guard s["merge"].isNull || confirmMerge(s) else { return }
                    Task { await agents.settleTidy(n, accept: true) }
                }
                .buttonStyle(.primary)
            }
            .controlSize(.small)
        }
    }

    /// Says all a merge changes before it is made: who takes whose place where, and the duty it writes.
    private func confirmMerge(_ s: JSON) -> Bool {
        let from = s["merge"]["from"].array.map { $0["name"].str }.joined(separator: L.text("、")), into = s["merge"]["into"]["name"].str
        var what = L.text("团队预设、项目和值班里的 \(from) 都换成 \(into)。\(from) 归档，随时能恢复。")
        if let duty = s["merge"]["duty"].string {
            let now = store.employee(s["merge"]["into"]["id"].str)?.duty ?? ""
            what += "\n\n" + L.text("\(into) 的职责改成：\n\(duty)")
            if !now.isEmpty { what += "\n\n" + L.text("原来是：\n\(now)") }
        }
        return confirm(L.text("把 \(from) 并进 \(into)？"), what, ok: s["action"].str, destructive: false)
    }
}

// MARK: The presets

/// The teams kept to be used again, in any project: who is in each, which projects' work goes to it
/// by default, and what keeps it from working. A click changes one.
private struct PresetList: View {
    let store: AppStore

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Intro(L.text("一组配好的人，哪个项目都能用。文件夹、记忆和值班跟着项目走，不在这里。")).padding(.bottom, 12)
            if store.presets.isEmpty { EmptyNote(L.text("还没有团队预设。常用的一组人存下来，以后一点就能用。")) }
            ForEach(store.presets) { row($0) }
        }
    }

    private func row(_ p: Preset) -> some View {
        Line(flush: true, action: { store.show(.preset(PresetDraft(p))) }) {
            Faces(p.crew.people.map { store.person($0.who) }, size: 26, most: 4).frame(width: 148, alignment: .leading)
        } content: {
            VStack(alignment: .leading, spacing: 3) {
                TwoLines(p.name, p.line, strong: true)
                ForEach(p.problems, id: \.self) { fix in
                    HStack(spacing: 10) {
                        Text(fix.text).foregroundStyle(Color.you).fixedSize(horizontal: false, vertical: true)
                        if let action = fix.action, let tab = fix.tab.flatMap(AppStore.SettingsTab.init) {
                            Button(action) { store.openSettings(tab) }.buttonStyle(.textLink)
                        }
                    }
                    .font(.note)
                }
            }
        } trail: {
            HStack(spacing: 14) {
                if !p.usedBy.isEmpty {
                    Text(L.text("\(p.usedBy.joined(separator: L.text("、"))) 默认用它")).font(.note).foregroundStyle(Color.faint).lineLimit(2)
                }
                Button(L.text("用它开始")) { store.startsWork?.prepare(.preset(p.id), in: nil) }.buttonStyle(.line).controlSize(.small)
            }
        }
    }
}
