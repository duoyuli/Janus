import AppKit
import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// Settings › 数字员工: the digital employees, apart from the Agents they run on.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings_employees
struct EmployeesSettingsView: View {
    let store: AppStore
    let agents: AgentsStore

    var body: some View {
        ScrollView {
            EmployeesSection(store: store, agents: agents)
                .padding(20)
        }
    }
}

/// Digital employees: who uses which model, with which instructions and tools, listed by group.
/// A group's menu renames it, puts it on one Agent or exports it as employee files; 招聘顾问 designs
/// a group in a chat.
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_groups
struct EmployeesSection: View {
    let store: AppStore
    let agents: AgentsStore
    /// The group being renamed, and its new name.
    @Local private var renaming: String?
    @Local private var newName = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            SectionTitle(title: L.text("数字员工"), subtitle: L.text("给每位数字员工配 Agent、模型和指令；资源库全员可用。")) {
                if store.employee(AppStore.recruiter) != nil {
                    Button(L.text("找招聘顾问…")) { Task { await store.chatWithRecruiter() } }
                        .help(L.text("和招聘顾问聊聊你要做的事，它为你设计一组数字员工，聊完在对话里确认创建"))
                }
                Button(L.text("新建数字员工")) { store.newEmployee() }.buttonStyle(.primary)
            }
            if store.okAgents.isEmpty && !store.agents.isEmpty {
                Note(text: L.text("还没有通过检查的 Agent。可以先编辑数字员工，Agent 通过检查后才能运行。"), tone: .amber)
            }
            if store.employees.isEmpty {
                EmptyState(title: L.text("还没有数字员工"), detail: L.text("先建一个负责人，再加几位协作者，团队就能开工。")) {
                    Button(L.text("新建数字员工")) { store.newEmployee() }.buttonStyle(.primary)
                }
            } else {
                ForEach(store.employeeSections, id: \.group) { section in group(section.group, section.employees) }
            }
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

    private func group(_ g: String, _ members: [Employee]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Text(AppStore.groupTitle(g)).font(.headline)
                Text(verbatim: "\(members.count)").font(.caption).foregroundStyle(.secondary).monospacedDigit()
                Spacer()
                MoreMenu(label: L.text("\(AppStore.groupTitle(g)) 的整组操作")) {
                    Menu(L.text("整组改用 Agent")) {
                        ForEach(store.agents, id: \.self) { agent in
                            Button(agent["name"].str) { Task { await agents.bindEmployeeGroup(g, agent: agent["id"].str) } }
                        }
                    }
                    .disabled(store.agents.isEmpty)
                    if !g.isEmpty {
                        Button(L.text("重命名…")) { newName = g; renaming = g }
                        Button(L.text("导出为文件…")) { Task { await agents.exportEmployeeGroup(g) } }
                    }
                }
            }
            Card(padding: 0, spacing: 0) {
                ForEach(members, id: \.self) { employee in row(employee); if employee != members.last { Divider() } }
            }
        }
        .padding(.top, 4)
    }

    private func row(_ employee: Employee) -> some View {
        let agent = store.agent(employee.agent)
        let k = agent.flatMap { store.kind($0["kind"].str) }
        return HStack(spacing: 0) {
            edit(employee, agent, k)
            Button(L.text("试聊")) { Task { await store.startsChats?.tryChat(employee: employee.id) } }
                .disabled(employee.unavailable != nil)
                .help(employee.unavailable ?? L.text("和 \(employee.name) 开一个对话试试"))
                .padding(.trailing, 12)
        }
    }

    private func edit(_ employee: Employee, _ agent: JSON?, _ k: JSON?) -> some View {
        Button { store.editEmployee(employee.json) } label: {
            HStack(spacing: 12) {
                Avatar(initials: employee.displayInitials, color: employee.color, size: 30, employee: employee.id)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) { Text(employee.name).fontWeight(.semibold); if employee.lead { Pill(L.text("负责人"), .violet) } }
                    Text(employee.line).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer()
                if let agent {
                    HStack(spacing: 6) {
                        Avatar(initials: k?["init"].str ?? "?", color: k?["color"].str ?? "#64748b", size: 18)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(agent["name"].str).font(.callout.weight(.medium))
                            Text(verbatim: employee.modelLine ?? "").font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    .frame(width: 200, alignment: .leading)
                } else {
                    Text(L.text("未选择 Agent")).foregroundStyle(Tone.amber.color).frame(width: 200, alignment: .leading)
                }
                Image(systemName: "chevron.right").foregroundStyle(.tertiary)
            }
            .padding(12)
            .contentShape(Rectangle())
            .hoverable(0)
        }
        .buttonStyle(.plain)
        .help(L.text("编辑 \(employee.name)"))
    }

}

/// One column, top to bottom, the way the employee is read.
package struct EmployeeEditor: View {
    let store: AppStore
    let agents: AgentsStore
    let original: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var draft: JSON = [:]
    @Local private var saving = false
    @Local private var colors = false
    /// What the service says of the draft: whether it may lead, and its Agent's controls with the
    /// draft's values and its tile's initials (`POST /api/employees/draft`).
    @Local private var judged: JSON = .null
    /// This editor, for what the server told it (`AgentsStore.employeeEditorJudged`).
    @Local private var me = UUID()
    /// The picture chosen here, saved with the employee.
    @Local private var picture = PictureChange.unchanged

    package init(store: AppStore, agents: AgentsStore, original: JSON) {
        self.store = store
        self.agents = agents
        self.original = original
    }

    enum PictureChange: Equatable {
        case unchanged
        case set(Data)
        case remove
    }

    package var body: some View {
        let agent = store.agent(draft["agent"].str)
        let opt = agent?["options"] ?? .null
        // The levels the picked model offers, as the server reads them per model.
        let effort = opt["effortFor"][draft["model"].str]
        // 「历史版本…」 shows the versions in place of the form, which keeps what was typed.
        let history = agents.employeeHistory
        SheetLayout(title: history.shown ? L.text("历史版本") : draft["id"].truthy ? L.text("编辑数字员工") : L.text("新建数字员工"),
                    subtitle: history.shown ? draft["name"].str : store.employeeStats["employees"][draft["id"].str]["line"].str) {
            // The picture and the color in one place: a click opens both, an image dropped on it is taken.
            Button { colors.toggle() } label: {
                Avatar(initials: judged["displayInitials"].str, color: draft["color"].str, size: 40,
                       employee: picture == .remove ? "" : draft["id"].str, picture: chosen)
            }
            .buttonStyle(.plain).hoverable(Avatar.radius(40)).help(L.text("换头像：选颜色或图片，也可以直接把图片拖进来")).accessibilityLabel(L.text("数字员工头像"))
            .dropDestination(for: URL.self) { urls, _ in choose(urls.first) }
            .popover(isPresented: $colors, width: Popover.width) {
                VStack(alignment: .leading, spacing: 10) {
                    Text(L.text("头像")).font(.headline)
                    HStack(spacing: 8) {
                        ForEach(AppStore.employeeColors, id: \.self) { col in
                            Button { draft["color"] = JSON(col); colors = false } label: {
                                Circle().fill(Color(hex: col)).frame(width: 22, height: 22)
                                    .overlay(Circle().strokeBorder(Color.primary, lineWidth: draft["color"].str == col ? 2 : 0).padding(-3))
                                    .padding(3)
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(col)
                            .accessibilityAddTraits(draft["color"].str == col ? .isSelected : [])
                        }
                    }
                    Text(L.text("没有头像图片时，显示这个颜色和文字。")).font(.caption).foregroundStyle(.secondary)
                    Divider()
                    HStack(spacing: 8) {
                        Button(L.text("选择图片…")) { colors = false; pickPicture() }
                            .help(L.text("选张图片当头像，会裁成正方形"))
                        if hasPicture { Button(L.text("移除图片")) { picture = .remove; colors = false } }
                    }
                }
            }
        } content: {
            if history.shown {
                EmployeeHistoryView(store: store, agents: agents, employee: draft["id"].str)
            } else {
                VStack(alignment: .leading, spacing: 14) {
                    if store.offersRecruiter(draft), let recruiter = store.employee(AppStore.recruiter) {
                        // The shortcut from adding someone by hand to having them designed in a chat.
                        HStack(spacing: 10) {
                            Avatar(initials: recruiter.displayInitials, color: recruiter.color, size: 26, employee: recruiter.id)
                            Text(L.text("不知道怎么写职责和指令？和招聘顾问聊聊你要做的事，它帮你设计好，你确认后创建。"))
                                .font(.callout).fixedSize(horizontal: false, vertical: true)
                            Spacer()
                            Button(L.text("找招聘顾问")) { recruit() }
                        }
                        .padding(10)
                        .background(Color.soft, in: RoundedRectangle(cornerRadius: Radius.control))
                    }
                    FormField(L.text("名称")) { TextField("Reviewer", text: bind("name")).textFieldStyle(.roundedBorder) }
                    FormField(L.text("职责")) {
                        TextField(L.text("独立检查变更，寻找风险与反例"), text: bind("duty")).textFieldStyle(.roundedBorder)
                        Text(L.text("写它擅长什么、交付什么，负责人据此派活。")).font(.caption).foregroundStyle(.secondary)
                    }
                    seedUpdate("duty", L.text("默认职责有新版本。你改过这一项，所以升级时没有替换。"))
                    FormField(L.text("分组")) {
                        HStack(spacing: 6) {
                            TextField(L.text("不分组"), text: bind("group")).textFieldStyle(.roundedBorder)
                            Menu {
                                ForEach(store.employeeGroups.filter { !$0.isEmpty }, id: \.self) { g in Button(g) { draft["group"] = JSON(g) } }
                            } label: { Image(systemName: "chevron.down").foregroundStyle(.secondary) }
                            .quietMenu(hover: 5)
                            .disabled(store.employeeGroups.allSatisfy(\.isEmpty))
                            .help(L.text("选一个已有的分组"))
                            .accessibilityLabel(L.text("选一个已有的分组"))
                        }
                        Text(L.text("按团队或行业归类，只用来管理，负责人看不到。")).font(.caption).foregroundStyle(.secondary)
                    }
                    // Switches line up at the trailing edge, as on the settings panes.
                    SettingRow(title: L.text("可以担任负责人"), detail: judged["leadNote"].str, font: .body) {
                        Toggle(L.text("可以担任负责人"), isOn: Binding(get: { draft["lead"].truthy }, set: { draft["lead"] = JSON($0) }))
                            .labelsHidden().toggleStyle(.switch)
                            // One that may no longer lead (its Agent changed) can still be switched off.
                            .disabled(!judged["canLead"].truthy && !draft["lead"].truthy)
                    }
                    SettingRow(title: L.text("可以在对话里提议数字员工"), detail: L.text("在对话里为你设计数字员工，你看过、勾选后才创建"), font: .body) {
                        Toggle(L.text("可以在对话里提议数字员工"), isOn: Binding(get: { draft["proposeEmployees"].truthy }, set: { draft["proposeEmployees"] = JSON($0) }))
                            .labelsHidden().toggleStyle(.switch)
                    }

                    section(L.text("指令"))
                    TextArea(text: bind("prompt"), placeholder: L.text("告诉这个数字员工怎么做事，例如：先读相关代码和已有测试；重点检查边界条件、错误处理和测试覆盖。"),
                             minHeight: 120, maxHeight: 260, label: L.text("指令"))
                    Text(L.text("作为系统提示词交给 Agent，整个会话都有效。")).font(.caption).foregroundStyle(.secondary)
                    seedUpdate("prompt", L.text("默认指令有新版本。你改过这一项，所以升级时没有替换。"))

                    section(L.text("由谁来做"))
                    HStack(alignment: .top, spacing: 12) {
                        FormField("Agent") {
                            Picker("Agent", selection: Binding(get: { draft["agent"].str }, set: { draft["agent"] = JSON($0); draft["model"] = ""; draft["effort"] = ""; draft["session"] = [:] })) {
                                Text(L.text("选择 Agent")).tag("")
                                ForEach(store.agents, id: \.self) { x in Text(x["name"].str).tag(x["id"].str) }
                            }
                            .labelsHidden()
                        }
                        FormField(L.text("模型")) {
                            if agent == nil { Picker(L.text("模型"), selection: .constant("")) { Text(L.text("先选择 Agent")).tag("") }.labelsHidden().disabled(true) }
                            else if !opt["model"]["options"].array.isEmpty {
                                Picker(L.text("模型"), selection: Binding(get: { draft["model"].str }, set: { model in
                                    draft["model"] = JSON(model)
                                    // A level the new model does not offer goes.
                                    if !opt["effortFor"][model]["options"].array.contains(where: { $0["value"] == draft["effort"] }) { draft["effort"] = "" }
                                })) {
                                    Text(verbatim: L.text("默认（\(opt["model"]["current"].str)）")).tag("")
                                    ForEach(opt["model"]["options"].array, id: \.self) { o in Text(o["name"].truthy ? o["name"].str : o["value"].str).tag(o["value"].str) }
                                }
                                .labelsHidden()
                            } else if let agent, let hint = CheckHint(agent["modelsHint"]) {
                                // No models read yet: what the server says of the check that reads them.
                                if hint.check { Button(hint.text) { Task { await agents.checkAgent(agent["id"].str) } }.buttonStyle(.link) }
                                else { Text(hint.text).foregroundStyle(.secondary) }
                            }
                        }
                        FormField(L.text("推理强度")) {
                            if !effort["options"].array.isEmpty {
                                Picker(L.text("推理强度"), selection: bind("effort")) {
                                    Text(verbatim: effort["current"].truthy ? L.text("默认（\(effort["current"].str)）") : L.text("默认")).tag("")
                                    ForEach(effort["options"].array, id: \.self) { o in Text(o["name"].truthy ? o["name"].str : o["value"].str).tag(o["value"].str) }
                                }
                                .labelsHidden()
                            } else { Picker(L.text("推理强度"), selection: .constant("")) { Text(L.text("默认")).tag("") }.labelsHidden().disabled(true) }
                        }
                    }

                    section(L.text("权限"), trailing: judged["permissions"].array.isEmpty ? "" : L.text("\(agent?["name"].str ?? "") 的权限模式"))
                    permissions(agent)
                    if agent?["options"]["controls"].exists == true {
                        Text(L.text("要不要先问你，由 Agent 自己判断；它发来的审批、表单和链接都进「收件箱」。")).font(.caption).foregroundStyle(.secondary)
                    }
                    otherControls(agent)
                }
            }
        } footer: {
            if history.shown {
                Button(L.text("返回编辑")) { agents.employeeHistory = EmployeeHistory() }
                Spacer(minLength: 0)
                if let version = history.restorable {
                    Button(L.text("恢复到这一版")) { restore(version) }
                        .buttonStyle(.primary)
                        .help(L.text("把这一版存成新的一版，现在的内容也留在历史里"))
                }
            } else {
                if draft["id"].truthy {
                    SheetDelete(title: L.text("删除…")) { remove() }
                    // Every save kept a version: what each changed, and putting one back.
                    Button(L.text("历史版本…")) { Task { await agents.showEmployeeHistory(draft["id"].str) } }
                }
                let unnamed = draft["name"].str.trimmingCharacters(in: .whitespaces).isEmpty
                SheetActions(primary: draft["id"].truthy ? L.text("保存") : L.text("创建"), dirty: draft != original || picture != .unchanged, busy: saving,
                             disabled: unnamed, help: unnamed ? L.text("先填写名称") : "") { save() }
            }
        }
        .frame(minWidth: 620, idealWidth: 680, minHeight: 480, idealHeight: 760)
        .onAppear { draft = original }
        .task(id: "\(draft["agent"].str)|\(draft["session"])|\(agent?["options"] ?? .null)|\(draft["name"].str)|\(draft["initials"].str)") {
            if let j = await agents.judgeEmployeeDraft(draft, for: me) { judged = j }
        }
        .onDisappear { agents.employeeEditorGone(me); agents.employeeHistory = EmployeeHistory() }
    }

    private func bind(_ k: String) -> Binding<String> {
        Binding(get: { draft[k].str }, set: { v in draft[k] = JSON(v); if k == "name" && !draft["id"].truthy { draft["initials"] = "" } })
    }

    /// A default digital employee whose `field` the person edited, when Janus ships newer default
    /// text for it: show the new text and let them take it or keep theirs.
    @ViewBuilder private func seedUpdate(_ field: String, _ note: String) -> some View {
        if draft["id"].truthy, let text = draft["seedUpdates"][field].string {
            Note(text: note, tone: .blue) {
                DisclosureGroup(L.text("查看新版")) {
                    Text(text).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading).padding(.top, 4)
                }
                // A sheet: the style set on the main window does not reach it.
                .disclosureGroupStyle(.row)
            } actions: {
                Button(L.text("采用新版")) { chooseSeed(field, adopt: true) }.buttonStyle(.primary)
                Button(L.text("保留我的")) { chooseSeed(field, adopt: false) }
            }
        }
    }

    private func chooseSeed(_ field: String, adopt: Bool) {
        Task {
            do {
                let saved = try await agents.seedChoice(draft["id"].str, field, adopt: adopt)
                draft[field] = saved[field]
                draft["seed"] = saved["seed"]
                var updates = draft["seedUpdates"].object
                updates[field] = nil
                draft["seedUpdates"] = .object(updates)
                store.show(adopt ? L.text("已采用新版") : L.text("已保留你的版本"))
            } catch {
                store.fail(error)
            }
        }
    }

    private func section(_ t: String, trailing: String = "", count: Int = 0, action: (String, () -> Void)? = nil) -> some View {
        HStack {
            Text(t).font(.headline)
            if count > 0 { Pill("\(count)") }
            Spacer()
            if !trailing.isEmpty { Text(trailing).font(.caption).foregroundStyle(.secondary) }
            if let action { Button(action.0, action: action.1).buttonStyle(.link) }
        }
        .padding(.top, 6)
    }

    // MARK: Session controls: whatever the agent declares

    @ViewBuilder private func permissions(_ agent: JSON?) -> some View {
        if let agent {
            // No permission modes read yet: what the server says of the check that reads them.
            if let hint = CheckHint(agent["permissionsHint"]) {
                if hint.check {
                    Note(text: hint.text, tone: hint.tone) {
                        Button(L.text("检查 Agent")) { Task { await agents.checkAgent(agent["id"].str) } }
                    }
                } else { Note(text: hint.text, tone: hint.tone) }
            } else {
                let perms = judged["permissions"].array
                if perms.isEmpty { Note(text: L.text("\(agent["name"].str) 没有权限模式：工具直接执行，不经审批，能改工作目录里的文件。")) }
                ForEach(perms, id: \.self) { x in
                    let v = x["value"]
                    if ControlType.of(x) == .boolean {
                        Toggle(isOn: Binding(get: { v.bool ?? false }, set: { setCtrl(x, JSON($0)) })) {
                            VStack(alignment: .leading, spacing: 1) { Text(x["name"].str); if x["desc"].truthy { Text(x["desc"].str).font(.caption).foregroundStyle(.secondary) } }
                        }
                        .toggleStyle(.switch)
                    } else {
                        VStack(alignment: .leading, spacing: 6) {
                            HStack { Text(x["name"].str).fontWeight(.semibold); if x["desc"].truthy { Text(x["desc"].str).font(.caption).foregroundStyle(.secondary) } }
                            ForEach(x["options"].array, id: \.self) { o in
                                let on = o["value"] == v
                                let icon = o["icon"].string ?? "checkmark.shield", risky = o["widens"].truthy
                                Button { setCtrl(x, o["value"]) } label: {
                                    ChoiceLabel(title: o["name"].truthy ? o["name"].str : o["value"].str, sub: o["desc"].str, on: on,
                                                symbol: icon, risky: risky, badge: o["value"] == x["default"] ? L.text("默认") : "", fill: true)
                                }
                                .buttonStyle(.plain)
                                .accessibilityAddTraits(on ? .isSelected : [])
                            }
                        }
                    }
                }
            }
        } else {
            Note(text: L.text("先选 Agent，权限选项由它自己声明。"))
        }
    }

    @ViewBuilder private func otherControls(_ agent: JSON?) -> some View {
        let rest = judged["others"].array
        if !rest.isEmpty {
            section(L.text("会话选项"), trailing: L.text("\(agent?["name"].str ?? "") 提供"))
            ForEach(rest, id: \.self) { x in
                let v = x["value"]
                HStack {
                    VStack(alignment: .leading, spacing: 1) { Text(x["name"].str); if x["desc"].truthy { Text(x["desc"].str).font(.caption).foregroundStyle(.secondary) } }
                    Spacer()
                    if ControlType.of(x) == .boolean {
                        Toggle(x["name"].str, isOn: Binding(get: { v.bool ?? false }, set: { setCtrl(x, JSON($0)) })).labelsHidden().toggleStyle(.switch)
                    } else {
                        Picker(x["name"].str, selection: Binding(get: { v.str }, set: { setCtrl(x, JSON($0)) })) {
                            ForEach(x["options"].array, id: \.self) { o in Text((o["name"].truthy ? o["name"].str : o["value"].str) + (o["value"] == x["default"] ? L.text("（默认）") : "")).tag(o["value"].str) }
                        }
                        .labelsHidden().frame(width: 220)
                    }
                }
            }
        }
    }

    /// Choosing the default drops the key, so the employee follows the default if it changes.
    private func setCtrl(_ x: JSON, _ v: JSON) {
        var s = draft["session"].isNull ? [:] : draft["session"]
        if v == x["default"] { var o = s.object; o[x["id"].str] = nil; s = .object(o) } else { s[x["id"].str] = v }
        draft["session"] = s
    }

    /// The picture chosen here and not saved yet.
    private var chosen: NSImage? {
        if case .set(let png) = picture { return NSImage(data: png) }
        return nil
    }

    private var hasPicture: Bool {
        switch picture {
        case .set: true
        case .remove: false
        case .unchanged: store.employee(draft["id"].str).map { !$0.avatar.isEmpty } == true
        }
    }

    private func pickPicture() {
        colors = false
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        panel.message = L.text("选张图片当头像，会裁成正方形")
        if panel.runModal() == .OK { _ = choose(panel.url) }
    }

    /// Take an image file as the picture, saved with the employee; the service crops it square.
    @discardableResult
    private func choose(_ url: URL?) -> Bool {
        guard let url, let data = try? Data(contentsOf: url), NSImage(data: data) != nil else {
            if url != nil { store.show(L.text("这个文件不是图片")) }
            return false
        }
        picture = .set(data)
        return true
    }

    private func save() {
        $saving.run {
            do {
                let saved = try await store.save(.employees, draft)
                switch picture {
                case .set(let image): try await agents.setAvatar(saved["id"].str, image: image)
                case .remove: try await agents.setAvatar(saved["id"].str, image: nil)
                case .unchanged: break
                }
                store.show(L.text("已保存数字员工 \(saved["name"].str)"))
                dismiss()
            } catch { store.fail(error) }
        }
    }

    /// Leave the new employee for a chat with 招聘顾问, asking first if something was typed.
    private func recruit() {
        guard draft == original || confirmDiscard() else { return }
        Task { await store.chatWithRecruiter() }
    }

    /// Put `version` back, letting go of what was typed here first.
    private func restore(_ version: Int) {
        guard (draft == original && picture == .unchanged) || confirmDiscard() else { return }
        Task { await agents.restoreEmployee(draft["id"].str, version: version) }
    }

    private func remove() {
        guard confirm(L.text("删除数字员工「\(draft["name"].str)」？"), ok: L.text("删除")) else { return }
        Task {
            do { try await store.delete(.employees, draft["id"].str); dismiss() } catch { store.fail(error) }
        }
    }
}

/// A card's runtime line: the version Janus starts this kind of Agent with, and a quiet menu back
/// to an installed version. Janus keeps it up to date in the background, so the line stays out of
/// the way; only an update that did not finish asks for a look.
// @project-doc docs/architecture/20261031-runtimes.md#api_shape
struct RuntimeLine: View {
    let store: AppStore
    let agents: AgentsStore
    let a: JSON
    @Local private var why = false

    private var id: String { a["id"].str }
    private var line: JSON { a["line"] }
    private var running: Bool { line["running"].truthy }
    private var word: String? { RuntimeText.word(a, seen: agents.autoUpdateSeen) }
    private var shown: Bool { !line["menu"].array.isEmpty }
    /// A failed install, rather than a failed update: its notes and button say install.
    private var installFailed: Bool { RuntimeText.State.of(a) == .installFailed }

    var body: some View {
        HStack(spacing: 8) {
            info
            if let failure = line["failure"].string {
                Text(failure)
                    .font(.caption).foregroundStyle(Tone.red.color)
                    .accessibilityHidden(true)
                Button(L.text("查看原因")) { why.toggle() }
                    .buttonStyle(.link).font(.caption)
                    // One element to reach and open the popover from the keyboard or VoiceOver.
                    .accessibilityLabel(installFailed ? L.text("安装没成功，查看原因") : L.text("更新没成功，查看原因"))
                    .popover(isPresented: $why, width: Popover.wide) { reason }
            }
            Spacer(minLength: 8)
            if shown {
                menu
            } else if line["install"].truthy {
                Button(L.text("安装")) { Task { await agents.runtimeAction(id, .install) } }
                    .buttonStyle(.link).font(.caption).disabled(running)
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 6)
        .help(line["hover"].str)
        .onDisappear { agents.acknowledgeAutoUpdate(a) }
    }

    /// The label, the version and the one short word that belongs with them. A failure is a button
    /// of its own, so it stays outside this group.
    private var info: some View {
        HStack(spacing: 8) {
            Image(systemName: "shippingbox").font(.caption).foregroundStyle(.tertiary)
            if a["current"].truthy {
                Text(L.text("运行组件")).font(.caption).foregroundStyle(.secondary)
                Text(a["current"].str).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                if let word {
                    Text(word).font(.caption).foregroundStyle(.secondary)
                }
                if a["pinned"].truthy { Text(L.text("不会自动更新")).font(.caption).foregroundStyle(.secondary) }
            } else if let word {
                // "运行组件还没装" or "安装中…" says what the label would say, once.
                Text(word).font(.caption).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(accessibilityLine)
    }

    /// What VoiceOver reads for the row as one element. The menu is an element of its own (its
    /// action must stay reachable), so the row names it too: 「运行组件 <版本>，切回历史版本」,
    /// with 「不会自动更新」 while the version is pinned (P1 AC-16).
    private var accessibilityLine: String {
        var parts: [String]
        if a["current"].truthy {
            parts = [L.text("运行组件"), a["current"].str]
            if let word { parts.append(word) }
            if a["pinned"].truthy { parts.append(L.text("不会自动更新")) }
        } else {
            parts = [word ?? L.text("运行组件")]
        }
        if shown { parts.append(L.text("切回历史版本")) }
        return parts.joined(separator: L.text("，"))
    }

    /// The version menu: a native menu, so Tab reaches it, Space or Return opens it and Esc closes
    /// it. A plain button style keeps it grey like the rest of the line instead of brand blue.
    private var menu: some View {
        let items = line["menu"].array
        return Menu {
            ForEach(Array(items.enumerated()), id: \.offset) { i, item in
                Button(item["label"].str) {
                    Task {
                        switch AgentsStore.RuntimeAction(rawValue: item["action"].str) {
                        case .use: await agents.runtimeAction(id, .use, version: item["version"].str)
                        case .install: await agents.runtimeAction(id, .install)
                        case nil: break
                        }
                    }
                }
                if AgentsStore.RuntimeAction(rawValue: item["action"].str) == .install && i + 1 < items.count { Divider() }
            }
        } label: {
            HStack(spacing: 3) {
                Text(L.text("切回历史版本"))
                Image(systemName: "chevron.right").font(.system(size: 8, weight: .semibold)).accessibilityHidden(true)
            }
            .font(.caption).foregroundStyle(.secondary)
            .padding(.horizontal, 4).padding(.vertical, 2)
            .contentShape(Rectangle())
        }
        .quietMenu(hover: 4)
        .disabled(running)
        .help(L.text("切到装过的版本。同一类 Agent 共用这个组件，切换后从下个会话开始用。"))
        .accessibilityLabel(L.text("切回历史版本"))
    }

    /// What a failed update or install shows when the person asks why: the server-worded reason,
    /// Janus's own recent steps, a retry and the whole log. The popover never shows the install
    /// tool's command line or output; 「查看日志」 opens the complete log instead (P1 AC-15).
    private var reason: some View {
        let recent = line["notes"].strings
        return VStack(alignment: .leading, spacing: 10) {
            if let p = Problem(line["problem"]) {
                ProblemView(problem: p, store: store)
            } else {
                Text(line["detail"].str)
                    .font(.callout).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
            if !recent.isEmpty {
                DisclosureGroup(L.text("最近日志")) {
                    CodeBlock(text: recent.joined(separator: "\n"), maxHeight: 160)
                }
                .disclosureGroupStyle(.row)
            }
            HStack(spacing: 14) {
                Button(installFailed ? L.text("安装") : L.text("重试更新")) {
                    why = false
                    Task { await agents.runtimeAction(id, .install) }
                }
                .disabled(running)
                Button(L.text("查看日志")) {
                    DocumentWindow.open(store, path: "\(id).log", title: L.text("运行组件日志"), source: store.runtimeLog(id))
                }
                .buttonStyle(.link)
            }
        }
    }
}
