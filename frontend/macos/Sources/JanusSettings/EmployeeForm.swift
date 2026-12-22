import AppKit
import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// What a digital employee is, to read and change: picture and group, name, what it is for, its
/// instructions, who does the work and how, and what it may do. The settings' page shows it for the
/// one chosen, the sheet for a new one; both keep it in an `EmployeeEdit`.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings_employees
struct EmployeeForm: View {
    let store: AppStore
    let agents: AgentsStore
    @Bindable var edit: EmployeeEdit
    /// Goes to another employee: the one who does much the same already.
    let look: (String) -> Void
    @Local private var face = false

    private var draft: JSON { edit.draft }
    private var agent: JSON? { store.agent(draft["agent"].str) }

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack(spacing: 14) {
                Button(L.text("换头像")) { face = true }
                    .buttonStyle(.line).controlSize(.small)
                    .help(L.text("选颜色或图片，也可以把图片拖到头像上"))
                    .popover(isPresented: $face, width: Popover.width) { FacePicker(store: store, agents: agents, edit: edit) { face = false } }
                HStack(spacing: 8) {
                    Text(L.text("分组")).foregroundStyle(Color.dim)
                    GroupField(groups: store.employeeGroups.filter { !$0.isEmpty }, group: text("group"))
                }
            }
            FormField(L.text("名字")) { TextField("", text: text("name")).field().accessibilityLabel(L.text("名字")) }
            VStack(alignment: .leading, spacing: 8) {
                FormField(L.text("职责")) {
                    TextField(L.text("独立检查变更，寻找风险与反例"), text: text("duty")).field().accessibilityLabel(L.text("职责"))
                    duty.font(.note).foregroundStyle(Color.faint)
                }
                seedUpdate("duty", L.text("默认职责有新版本。你改过这一项，所以升级时没有替换。"))
            }
            VStack(alignment: .leading, spacing: 8) {
                FormField(L.text("指令"), hint: L.text("告诉它怎么做事，整个会话都有效。")) {
                    TextArea(text: text("prompt"), placeholder: L.text("例如：先读相关代码和已有测试；重点检查边界条件、错误处理和测试覆盖。"),
                             minHeight: 120, maxHeight: 300, label: L.text("指令"))
                }
                seedUpdate("prompt", L.text("默认指令有新版本。你改过这一项，所以升级时没有替换。"))
            }
            engine
            switches
        }
        .disabled(edit.saving)
        .task(id: [draft["agent"], draft["session"], draft["duty"], agent?["options"] ?? .null], debounce: .milliseconds(200)) { await agents.judge(edit) }
        .onAppear { agents.shows(edit) }
        .onDisappear { agents.hides(edit) }
    }

    private func text(_ key: String) -> Binding<String> {
        Binding(get: { draft[key].str }, set: { edit.draft[key] = JSON($0) })
    }

    private func flag(_ key: String) -> Binding<Bool> {
        Binding(get: { draft[key].truthy }, set: { edit.draft[key] = JSON($0) })
    }

    /// Under what it is for: someone who does much the same, as the server finds, or how to put it.
    // @project-doc docs/domains/20261031-agents_and_employees.md#similar_duty
    @ViewBuilder private var duty: some View {
        let similar = edit.judged["similar"]
        if let line = similar["line"].string {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(line).fixedSize(horizontal: false, vertical: true)
                Button(L.text("去看看")) { look(similar["id"].str) }.buttonStyle(.textLink).fixedSize()
            }
        } else {
            Text(L.text("写它擅长什么、交付什么，负责人据此派活。"))
        }
    }

    /// A default digital employee whose `field` the person edited, when Janus ships newer default
    /// text for it: show the new text and let them take it or keep theirs.
    @ViewBuilder private func seedUpdate(_ field: String, _ note: String) -> some View {
        if draft["id"].truthy, let text = draft["seedUpdates"][field].string {
            Note(text: note) {
                DisclosureGroup(L.text("查看新版")) {
                    Text(text).font(.note).foregroundStyle(Color.dim).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading).padding(.top, 4)
                }
                .disclosureGroupStyle(.row)
            } actions: {
                HStack(spacing: 8) {
                    Button(L.text("采用新版")) { Task { await agents.seedChoice(edit, field, adopt: true) } }.buttonStyle(.fill)
                    Button(L.text("保留我的")) { Task { await agents.seedChoice(edit, field, adopt: false) } }.buttonStyle(.line)
                }
                .controlSize(.small)
            }
        }
    }

    // MARK: Who does it

    /// The Agent it runs on, with what that Agent offers: its models, their levels, its permission
    /// modes and its other choices, all as the check read them.
    // @project-doc docs/architecture/20261217-macos_settings.md#employee_permissions
    private var engine: some View {
        let options = agent?["options"] ?? .null
        // The levels the picked model offers, as the server reads them per model.
        let effort = options["effortFor"][draft["model"].str]
        let permissions = edit.judged["permissions"].array.filter { ControlType.of($0) == .select }
        let others = edit.judged["others"].array.filter { ControlType.of($0) == .select }
        return FormField(L.text("由谁来做")) {
            FlowLayout(spacing: 8) {
                ChoiceField("Agent", choices: store.agents.map { Choice(id: $0["id"].str, title: $0["name"].str, detail: $0["summary"].str, agentKind: $0["kind"].str) },
                            chosen: draft["agent"].str, placeholder: L.text("选择 Agent")) { bind($0) }
                if !options["model"]["options"].array.isEmpty {
                    ChoiceField(L.text("模型"), choices: [Choice(id: "", title: L.text("默认模型"), detail: options["model"]["current"].str)] + options["model"]["options"].array.map(option),
                                chosen: draft["model"].str) { pick(model: $0, options["effortFor"]) }
                }
                if !effort["options"].array.isEmpty {
                    ChoiceField(L.text("推理强度"), choices: [Choice(id: "", title: L.text("推理默认"), detail: effort["current"].str)] + effort["options"].array.map(option),
                                chosen: draft["effort"].str) { edit.draft["effort"] = JSON($0) }
                }
                ForEach(permissions, id: \.["id"].str) { control($0) }
                ForEach(others, id: \.["id"].str) { control($0, named: true) }
            }
            notes
        }
    }

    /// One of the choices the Agent declares; `named` when what is chosen does not say of what.
    private func control(_ x: JSON, named: Bool = false) -> some View {
        ChoiceField(x["name"].str, choices: x["options"].array.map { o in
            Choice(id: o["value"].str, title: named ? L.text("\(x["name"].str)：\(label(o))") : label(o),
                   detail: o["value"] == x["default"] ? L.text("默认。\(o["desc"].str)") : o["desc"].str, symbol: o["icon"].string, widens: o["widens"].truthy)
        }, chosen: x["value"].str) { set(x, JSON($0)) }
    }

    /// Under those choices: what the permission chosen lets it do, or what the server says is still
    /// missing (a check that reads the models and modes).
    @ViewBuilder private var notes: some View {
        if let agent {
            ForEach(edit.judged["permissions"].array.filter { ControlType.of($0) == .select }, id: \.["id"].str) { x in
                if let o = x["options"].array.first(where: { $0["value"] == x["value"] }), o["desc"].truthy {
                    Text(L.text("\(label(o))：\(o["desc"].str)")).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                }
            }
            let hints = [CheckHint(agent["modelsHint"]), CheckHint(agent["permissionsHint"])].compactMap { $0 }
            ForEach(Array(hints.enumerated()), id: \.offset) { _, hint in
                if hint.check {
                    Button(hint.text) { Task { await agents.checkAgent(agent["id"].str) } }.buttonStyle(.textLink).font(.note)
                } else {
                    Text(hint.text).font(.note).foregroundStyle(Color.dim)
                }
            }
            if edit.judged.exists, edit.judged["permissions"].array.isEmpty, agent["permissionsHint"].isNull {
                Text(L.text("\(agent["name"].str) 没有权限模式：工具直接执行，不经审批，能改工作目录里的文件。")).font(.note).foregroundStyle(Color.dim)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Text(L.text("模型和权限有哪些，由 Agent 自己给出。它发来的审批和问题都进收件箱。")).font(.note).foregroundStyle(Color.faint)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func option(_ o: JSON) -> Choice { Choice(id: o["value"].str, title: label(o)) }
    private func label(_ o: JSON) -> String { o["name"].truthy ? o["name"].str : o["value"].str }

    /// On another Agent, what was chosen of the one before means nothing.
    private func bind(_ agent: String) {
        guard agent != draft["agent"].str else { return }
        edit.draft["agent"] = JSON(agent)
        edit.draft["model"] = ""
        edit.draft["effort"] = ""
        edit.draft["session"] = [:]
    }

    private func pick(model: String, _ efforts: JSON) {
        edit.draft["model"] = JSON(model)
        // A level the new model does not offer goes.
        if !efforts[model]["options"].array.contains(where: { $0["value"] == draft["effort"] }) { edit.draft["effort"] = "" }
    }

    /// Choosing the default drops the key, so the employee follows the default if it changes.
    private func set(_ x: JSON, _ v: JSON) {
        var session = draft["session"].object
        session[x["id"].str] = v == x["default"] ? nil : v
        edit.draft["session"] = .object(session)
    }

    // MARK: What it may do

    private var switches: some View {
        let toggles = (edit.judged["permissions"].array + edit.judged["others"].array).filter { ControlType.of($0) == .boolean }
        return VStack(spacing: 0) {
            SettingsRow(L.text("可以担任负责人"), edit.judged["leadNote"].str) {
                Toggle(L.text("可以担任负责人"), isOn: flag("lead"))
                    // One that may no longer lead (its Agent changed) can still be switched off.
                    .disabled(!edit.judged["canLead"].truthy && !draft["lead"].truthy)
            }
            SwitchRow(L.text("可以在对话里提议数字员工"), L.text("聊着聊着帮你设计新的人，你看过、勾选后才创建"), isOn: flag("proposeEmployees"))
            ForEach(toggles, id: \.["id"].str) { x in
                SwitchRow(x["name"].str, x["desc"].str, isOn: Binding(get: { x["value"].bool ?? false }, set: { set(x, JSON($0)) }))
            }
        }
    }
}

/// The group a digital employee is listed under: one there is, none, or a new one by its name.
private struct GroupField: View {
    let groups: [String]
    @Binding var group: String
    @Local private var open = false
    @Local private var new = ""

    var body: some View {
        Button(AppStore.groupTitle(group)) { open.toggle() }
        .buttonStyle(.fieldChoice)
        .help(L.text("只用来归类，负责人看不到"))
        .accessibilityLabel(L.text("分组")).accessibilityValue(AppStore.groupTitle(group))
        .picker(isPresented: $open, width: 240, upTo: 480) {
            ForEach(groups + [""], id: \.self) { g in PickRow(title: AppStore.groupTitle(g), on: g == group) { take(g) } }
            PickDivider()
            TextField(L.text("新的分组"), text: $new).field().padding(3).onSubmit { if !new.isEmpty { take(new) } }
        }
    }

    private func take(_ g: String) {
        group = g
        new = ""
        open = false
    }
}

/// A digital employee's face as it stands in the form, and the same to click and to drop a picture on.
struct EditedFace: View {
    let store: AppStore
    let agents: AgentsStore
    let edit: EmployeeEdit
    let size: CGFloat
    @Local private var open = false

    var body: some View {
        Button { open = true } label: { Face(person, size: size, picture: picture) }
            .buttonStyle(.plain).hoverable(Face.radius(size))
            .help(L.text("换头像：选颜色或图片，也可以直接把图片拖进来")).accessibilityLabel(L.text("数字员工头像"))
            .dropDestination(for: URL.self) { urls, _ in edit.take(urls.first, store) }
            .popover(isPresented: $open, width: Popover.width) { FacePicker(store: store, agents: agents, edit: edit) { open = false } }
    }

    private var person: Person { Person(id: edit.id, name: edit.draft["name"].str, color: edit.draft["color"].str) }

    private var picture: NSImage? { edit.picture.flatMap(NSImage.init(data:)) }
}

/// The picture of a digital employee, a default face or one of the person's own, and the color it
/// is told apart by where there is no room for a picture.
private struct FacePicker: View {
    let store: AppStore
    let agents: AgentsStore
    let edit: EmployeeEdit
    let close: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            LazyVGrid(columns: Array(repeating: GridItem(.fixed(40), spacing: 6), count: 7), spacing: 6) {
                ForEach(agents.faces) { face in
                    let now = edit.picture == face.data || edit.picture == nil && store.employee(edit.id)?.avatar == face.id
                    Button {
                        edit.picture = face.data
                        close()
                    } label: {
                        Image(nsImage: face.image).resizable().frame(width: 40, height: 40)
                            .clipShape(RoundedRectangle(cornerRadius: Radius.field))
                            .overlay(RoundedRectangle(cornerRadius: Radius.field).strokeBorder(Color.accent, lineWidth: now ? 2 : 0))
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(L.text("默认头像"))
                    .accessibilityAddTraits(now ? .isSelected : [])
                }
            }
            Button(L.text("选择图片…")) {
                close()
                let panel = NSOpenPanel()
                panel.allowedContentTypes = [.image]
                panel.message = L.text("选张图片当头像，会裁成正方形")
                if panel.runModal() == .OK { edit.take(panel.url, store) }
            }
            .buttonStyle(.line).controlSize(.small)
            Divider()
            HStack(spacing: 4) {
                let now = Hue.of(Person(id: edit.id, name: "", color: edit.draft["color"].str))
                ForEach(Array(Hue.allCases.dropFirst()), id: \.self) { hue in
                    Button {
                        edit.draft["color"] = JSON(hue.hex)
                        close()
                    } label: {
                        RoundedRectangle(cornerRadius: Radius.chip).fill(hue.color).frame(width: 22, height: 22)
                            .padding(4)
                            .overlay(RoundedRectangle(cornerRadius: Radius.field).strokeBorder(Color.ink, lineWidth: hue == now ? 1.5 : 0))
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(hue.hex)
                    .accessibilityAddTraits(hue == now ? .isSelected : [])
                }
            }
            Text(L.text("放不下头像的地方，用这个颜色认出它。")).font(.note).foregroundStyle(Color.faint)
                .fixedSize(horizontal: false, vertical: true)
        }
        .task { await agents.loadFaces() }
    }
}

extension EmployeeEdit {
    /// Take the image file at `url` as the picture, saved with the employee; the service crops it
    /// square. Whether it is one.
    @discardableResult
    fileprivate func take(_ url: URL?, _ store: AppStore) -> Bool {
        guard let url else { return false }
        guard let data = try? Data(contentsOf: url), NSImage(data: data) != nil else {
            store.show(L.text("这个文件不是图片"))
            return false
        }
        picture = data
        return true
    }
}

/// A new digital employee, in a sheet over the settings: the same form, with 招聘顾问 offered for
/// whoever does not know what to write.
package struct EmployeeEditor: View {
    let store: AppStore
    let agents: AgentsStore
    @Environment(\.dismiss) private var dismiss
    @Local private var edit: EmployeeEdit

    package init(store: AppStore, agents: AgentsStore, original: JSON) {
        self.store = store
        self.agents = agents
        _edit = Local(initialValue: EmployeeEdit(original))
    }

    package var body: some View {
        let unnamed = edit.draft["name"].str.trimmingCharacters(in: .whitespaces).isEmpty
        SheetLayout(title: L.text("新建数字员工")) {
            EditedFace(store: store, agents: agents, edit: edit, size: 40)
        } content: {
            VStack(alignment: .leading, spacing: 18) {
                if store.offersRecruiter(edit.draft), let recruiter = store.employee(AppStore.recruiter) {
                    HStack(spacing: 12) {
                        Face(recruiter.person, size: 26)
                        Text(L.text("不知道怎么写职责和指令？和招聘顾问聊聊你要做的事，它帮你设计好，你确认后创建。"))
                            .font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                        Button(L.text("找招聘顾问")) { recruit() }.buttonStyle(.fill).controlSize(.small)
                    }
                    .inset()
                }
                EmployeeForm(store: store, agents: agents, edit: edit) { id in
                    guard !edit.dirty || confirmDiscard() else { return }
                    dismiss()
                    store.settingsEmployee = id
                }
            }
        } footer: {
            SheetActions(primary: L.text("创建"), dirty: edit.dirty, busy: edit.saving, disabled: unnamed, help: unnamed ? L.text("先填写名称") : "") {
                Task {
                    guard let saved = await agents.save(edit) else { return }
                    store.settingsEmployee = saved["id"].str
                    dismiss()
                }
            }
        }
        .frame(minWidth: 580, idealWidth: 640, minHeight: 480, idealHeight: 720)
    }

    /// Leave the new employee for a chat with 招聘顾问, asking first if something was typed.
    private func recruit() {
        guard !edit.dirty || confirmDiscard() else { return }
        Task { await store.chatWithRecruiter() }
    }
}
