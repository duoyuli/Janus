import SwiftUI

/// Settings › Agent: the Agents that chats and digital employees run on, each card with its login,
/// check and runtime version.
// @project-doc docs/architecture/20261206-macos_screens.md#screens
struct AgentsSettingsView: View {
    let store: AppStore

    var body: some View {
        ScrollView {
            AgentsSection(store: store)
                .padding(20)
        }
        // Read the runtime lines when the page opens; the global stream keeps them current.
        .task { await store.loadRuntimes() }
    }
}

/// Agents: each runs in its own process and config directory, without touching the user's own agents.
struct AgentsSection: View {
    let store: AppStore
    @Local private var editing: JSON?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            SectionTitle(title: "Agent", subtitle: L.text("每个 Agent 在独立的进程和配置目录里运行，不影响你本机的 Agent。")) {
                AgentSetupButton(store: store, place: .settings)
                Button(L.text("添加 Agent")) { editing = newDraft(store.agents.isEmpty ? "codex" : "claude") }
            }
            if store.agents.isEmpty {
                EmptyState(title: L.text("还没有接入 Agent"), detail: L.text("把本机在用的 Agent 搬过来，配置和凭据一起带上。")) {
                    HStack {
                        ForEach(store.meta["kinds"].array, id: \.self) { k in
                            Button { editing = newDraft(k["id"].str) } label: {
                                HStack {
                                    Avatar(initials: k["init"].str, color: k["color"].str, size: 28)
                                    VStack(alignment: .leading) { Text(L.catalogText(k["name"].str)).fontWeight(.semibold); Text(L.text("复制本机配置")).font(.caption).foregroundStyle(.secondary) }
                                }
                                .padding(8)
                            }
                            .help(L.text("复制本机 \(L.catalogText(k["name"].str)) 的配置和凭据"))
                        }
                    }
                    Button(L.text("用 API Key 或其他方式添加")) { editing = newDraft("codex") }.buttonStyle(.link)
                }
            } else {
                ForEach(store.agents, id: \.self) { agent in
                    Card(padding: 0, spacing: 0) {
                        AgentRow(store: store, agent: agent) { editing = agent } newEmployee: { store.newEmployee(agent: agent["id"].str) }
                        if let a = store.runtimes["runtimes"].array.first(where: { $0["id"].str == agent["kind"].str }) {
                            Divider().padding(.horizontal, 12)
                            RuntimeLine(store: store, a: a)
                        }
                    }
                }
            }
        }
        .sheet(isPresented: Binding(get: { editing != nil }, set: { if !$0 { editing = nil } })) {
            if let d = editing { AgentEditor(store: store, draft: d) }
        }
        .onAppear(perform: takeAgentRequest)
        .onChange(of: store.agentEditorRequest) { takeAgentRequest() }
    }

    /// Opens the agent editor another screen asked for: a new agent, or one by id.
    private func takeAgentRequest() {
        guard let request = store.agentEditorRequest else { return }
        store.agentEditorRequest = nil
        switch request {
        case let .new(kind, auth, template): editing = newDraft(kind, auth: auth, template: template)
        case let .existing(id): if let agent = store.agent(id) { editing = agent }
        }
    }

    private func newDraft(_ kind: String, auth: String? = nil, template: Bool = false) -> JSON {
        let k = store.kind(kind)
        let auth = auth ?? k?["auths"][0]["id"].str ?? ""
        let env = template ? store.auth(kind, auth)?["template"].str ?? "" : ""
        return ["kind": JSON(kind), "auth": JSON(auth), "name": k?["name"] ?? "", "api": "openai-completions", "prompt": "", "envText": JSON(env)]
    }
}

struct AgentRow: View {
    let store: AppStore
    let agent: JSON
    let edit: () -> Void
    let newEmployee: () -> Void

    var body: some View {
        let k = store.kind(agent["kind"].str)
        let (label, tone) = status
        let employees = store.employees.filter { $0.agent == agent["id"].str }
        let login = agent["loginLabel"].string
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 12) {
                Button(action: edit) {
                    HStack(spacing: 10) {
                        Avatar(initials: k?["init"].str ?? "?", color: k?["color"].str ?? "#64748b", size: 30)
                        VStack(alignment: .leading, spacing: 2) {
                            HStack(spacing: 6) {
                                Text(agent["name"].str).fontWeight(.semibold)
                                Text(agent["id"].str).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                            }
                            Text(agent["summary"].str).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        }
                    }
                    .contentShape(Rectangle())
                    .hoverable(Radius.control)
                }
                .buttonStyle(.plain)
                .help(L.text("编辑 \(agent["name"].str)"))
                Spacer()
                if employees.isEmpty { Button(L.text("新建数字员工"), action: newEmployee).buttonStyle(.link) }
                else {
                    HStack(spacing: -4) { ForEach(employees.prefix(4), id: \.self) { employee in Avatar(initials: employee.initials, color: employee.color, size: 20, employee: employee.id) } }
                    Text(verbatim: L.text("\(employees.count) 个数字员工")).font(.caption).foregroundStyle(.secondary)
                }
                Dot(tone: tone, text: label).frame(width: 90, alignment: .leading).accessibilityElement(children: .combine)
                MoreMenu {
                    if let login { Button(String("\(agent["loggedIn"].truthy ? L.text("重新登录") : L.text("登录")) \(login)")) { Task { await store.login(agent["id"].str) } } }
                    Button(L.text("检查配置")) { Task { await store.checkAgent(agent["id"].str) } }
                    Button(L.text("编辑…"), action: edit)
                    Button(L.text("在这个 Agent 上新建数字员工…"), action: newEmployee)
                    Divider()
                    Button(L.text("删除…"), role: .destructive) { remove() }
                }
            }
            extra(login)
        }
        .padding(12)
    }

    @ViewBuilder private func extra(_ login: String?) -> some View {
        if let login, LoginState.of(agent) == .running {
            VStack(alignment: .leading, spacing: 6) {
                Text(verbatim: L.text("按提示完成 \(login) 登录，完成后自动检查。")).font(.callout)
                if agent["loginLog"].truthy {
                    CodeBlock(text: agent["loginLog"].str, maxHeight: 160)
                    ForEach(agent["loginUrls"].strings, id: \.self) { u in if let url = URL(string: u) { Link(u, destination: url).font(.callout) } }
                }
            }
        } else if let login, !agent["loggedIn"].truthy {
            Note(text: L.text("还没有登录 \(login)。"), tone: .amber) { Button(L.text("登录")) { Task { await store.login(agent["id"].str) } } }
        } else if CheckStatus.of(agent) == .checking {
            CheckList(agent: agent)
        } else if CheckStatus.of(agent) == .error {
            VStack(alignment: .leading, spacing: 8) {
                if let p = Problem(agent["problem"]) {
                    ProblemNote(problem: p, store: store, here: "agents")
                }
                HStack {
                    Button(L.text("重新检查")) { Task { await store.checkAgent(agent["id"].str) } }
                    Button(L.text("修改配置"), action: edit)
                }
            }
        } else if CheckStatus.of(agent) == .unchecked {
            HStack { Text(L.text("还没有检查配置，读到模型后才能给数字员工使用。")).font(.callout).foregroundStyle(.secondary); Button(L.text("检查")) { Task { await store.checkAgent(agent["id"].str) } }.buttonStyle(.link) }
        }
    }

    /// The server's pill for the agent's `phase` (its sign-in, then its check), so the label
    /// cannot disagree with the buttons below it.
    private var status: (String, Tone) { servedPill(agent["pill"]) }

    private func remove() {
        let used = store.employees.filter { $0.agent == agent["id"].str }.map(\.name)
        let msg = used.isEmpty ? "" : L.text("这些数字员工正在使用它，删除后会变成未绑定，需要重新选择 Agent：\(used.joined(separator: L.text("、")))")
        guard confirm(L.text("删除「\(agent["name"].str)」和它的独立目录（包括登录凭据）？"), msg, ok: L.text("删除")) else { return }
        Task {
            do { try await store.delete(.agents, agent["id"].str); store.show(L.text("已删除 \(agent["name"].str)")) } catch { await store.loadSetup(); store.fail(error) }
        }
    }
}

/// The steps of an agent's check as the service lists them (`checks`): each recorded one with how
/// it went, and while the check runs the ones still to come.
struct CheckList: View {
    let agent: JSON

    var body: some View {
        let steps = agent["checks"].array
        if !steps.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(Array(steps.enumerated()), id: \.offset) { _, st in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        switch st["state"].str {
                        case "ok": Image(systemName: "checkmark.circle.fill").foregroundStyle(Tone.green.color)
                        case "failed": Image(systemName: "xmark.circle.fill").foregroundStyle(Tone.red.color)
                        case "running": ProgressView().controlSize(.mini)
                        default: Image(systemName: "circle").foregroundStyle(.tertiary)
                        }
                        Text(st["step"].str).font(.callout.weight(.medium)).frame(width: 80, alignment: .leading)
                        Text(st["detail"].str).font(.caption).foregroundStyle(.secondary).lineLimit(3)
                    }
                }
            }
        }
    }
}

/// Add or edit an Agent: type, auth, credentials, preset env, runtime and the custom prompt.
struct AgentEditor: View {
    let store: AppStore
    @Local var draft: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var query = ""
    @Local private var secrets: [String: String] = [:]
    @Local private var envDrafts = EnvDrafts()
    @Local private var preview: JSON?
    /// Why the local configuration could not be read.
    @Local private var previewProblem: Problem?
    @Local private var saving = false
    @Local private var idTouched = false
    @Local private var showSource = false
    @Local private var advanced = false
    /// The saved private values could not be read: their lines are names alone, which keep them.
    @Local private var valuesUnread = false

    /// The draft as opened, to tell whether Cancel would throw edits away.
    @Local private var saved: JSON

    init(store: AppStore, draft: JSON) {
        self.store = store
        _draft = Local(initialValue: draft)
        _saved = Local(initialValue: draft)
    }

    /// The suggested ID fills in by itself, so it does not count as an edit.
    private var dirty: Bool {
        func edits(_ j: JSON) -> JSON { var o = j.object; o["newId"] = nil; return .object(o) }
        return edits(draft) != edits(saved) || (idTouched && !draft["id"].truthy) || secrets.values.contains { !$0.isEmpty }
    }

    var body: some View {
        let editing = draft["id"].truthy
        let k = store.kind(draft["kind"].str) ?? [:]
        let prev = editing ? store.agent(draft["id"].str) : nil
        HStack(spacing: 0) {
            rail(editing)
                .frame(width: 210)
                .background(Color.sidebar)
            Divider()
            SheetLayout(title: editing ? L.text("编辑 \(prev?["name"].str ?? k["name"].str)") : L.text("添加 Agent"),
                        subtitle: L.catalogText(k["desc"].str)) {
                Avatar(initials: k["init"].str, color: k["color"].str, size: 40)
            } content: {
                form(k, prev, editing)
            } footer: {
                SheetActions(primary: editing ? L.text("保存") : L.text("创建"), dirty: dirty, busy: saving,
                             help: L.text("保存后自动检查：运行组件、凭据、启动、会话、一次真实回复，进度看卡片。")) { save() }
            }
        }
        .frame(minWidth: 760, idealWidth: 860, minHeight: 480, idealHeight: 640)
        .onAppear { store.agentEditorEnv = draft["envText"].str }
        .task { await showSavedValues() }
        .onChange(of: draft["envText"].str) { store.agentEditorEnv = draft["envText"].str }
        .onDisappear { store.agentEditorEnv = nil }
        .task(id: "\(draft["kind"].str)|\(draft["source"].str)|\(draft["auth"].str)") {
            guard draft["auth"].str == "import" else { return }
            preview = nil
            previewProblem = nil
            try? await Task.sleep(nanoseconds: 250_000_000)
            do { preview = try await store.localConfig(kind: draft["kind"].str, source: draft["source"].str) }
            catch { previewProblem = Problem.of(error).within(L.text("读不到本机配置")) }
        }
        .task(id: "\(draft["kind"].str)|\(draft["name"].str)") {
            // Readable id = folder name, suggested from type and name until the user types their own.
            guard !editing, !idTouched else { return }
            try? await Task.sleep(nanoseconds: 200_000_000)
            if let id = await store.suggestedAgentId(kind: draft["kind"].str, name: draft["name"].str), !idTouched { draft["newId"] = id }
        }
    }

    private func rail(_ editing: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            TextField(L.text("搜索 Agent 类型"), text: $query).textFieldStyle(.roundedBorder).padding(10)
            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    let q = query.lowercased()
                    let items = store.meta["kinds"].array.filter {
                        q.isEmpty || "\(L.catalogText($0["name"].str)) \($0["id"].str) \(L.catalogText($0["desc"].str))".lowercased().contains(q)
                    }
                    ForEach(items, id: \.self) { t in
                        Button { pickType(t["id"].str) } label: {
                            HStack(spacing: 8) {
                                Avatar(initials: t["init"].str, color: t["color"].str, size: 20)
                                Text(L.catalogText(t["name"].str)).lineLimit(1)
                                Spacer()
                                if t["id"].str == draft["kind"].str { Image(systemName: "checkmark").foregroundStyle(Color.accentColor).accessibilityHidden(true) }
                            }
                            .padding(.horizontal, 10).padding(.vertical, 6)
                            .background(t["id"].str == draft["kind"].str ? Color.accentColor.opacity(0.12) : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
                            .contentShape(Rectangle())
                            .hoverable(Radius.control)
                        }
                        .buttonStyle(.plain)
                        .disabled(editing)
                        .accessibilityAddTraits(t["id"].str == draft["kind"].str ? .isSelected : [])
                    }
                }
                .padding(.top, 4)
                .padding(.horizontal, 6)
            }
        }
    }

    private func str(_ k: String) -> Binding<String> { Binding(get: { draft[k].str }, set: { draft[k] = JSON($0) }) }

    @ViewBuilder private func form(_ k: JSON, _ prev: JSON?, _ editing: Bool) -> some View {
        let auths = k["auths"].array
        let auth = auths.first { $0["id"].str == draft["auth"].str } ?? auths.first
        VStack(alignment: .leading, spacing: 14) {
            // What this kind of Agent can't do in Janus, as the server words it (`note` of the kind).
            if k["note"].truthy {
                Label(L.catalogText(k["note"].str), systemImage: "info.circle")
                    .font(.callout).foregroundStyle(.secondary)
                    .padding(10).frame(maxWidth: .infinity, alignment: .leading)
                    .background(Color.soft, in: RoundedRectangle(cornerRadius: Radius.control))
            }
            HStack(alignment: .top, spacing: 12) {
                FormField(L.text("名称")) { TextField(L.catalogText(k["name"].str), text: str("name")).textFieldStyle(.roundedBorder) }
                FormField("ID", hint: store.meta["agentsDir"].str + "/" + (editing ? draft["id"].str : draft["newId"].str)) {
                    if editing { TextField("ID", text: .constant(draft["id"].str)).labelsHidden().textFieldStyle(.roundedBorder).disabled(true).font(.system(.body, design: .monospaced)) }
                    else { TextField("ID", text: Binding(get: { draft["newId"].str }, set: { draft["newId"] = JSON($0); idTouched = !$0.isEmpty }), prompt: Text(verbatim: "codex")).textFieldStyle(.roundedBorder).font(.system(.body, design: .monospaced)) }
                }
            }
            if let auth {
                FormField(L.text("认证"), hint: L.catalogText(auth["desc"].str)) {
                    Picker(L.text("认证"), selection: Binding(get: { auth["id"].str }, set: { next in
                        draft["envText"] = environment(for: draft["kind"].str, auth: next)
                        draft["auth"] = JSON(next)
                    })) {
                        ForEach(auths, id: \.self) { a in Text(L.catalogText(a["label"].str)).tag(a["id"].str) }
                    }
                    .pickerStyle(.segmented).labelsHidden()
                }
                if auth["id"].str == "import" {
                    if showSource { ForEach(auth["fields"].array, id: \.self) { f in inputField(f, prev) } }
                    importPreview(k)
                } else if auth["env"].truthy {
                    envField(auth)
                } else {
                    ForEach(auth["fields"].array, id: \.self) { f in inputField(f, prev) }
                }
                if auth["login"].truthy, let prev {
                    HStack {
                        Text(prev["loggedIn"].truthy ? L.text("已登录 \(auth["label"].str)。") : L.text("还没有登录。")).font(.callout).foregroundStyle(.secondary)
                        Button(prev["loggedIn"].truthy ? L.text("重新登录") : L.text("现在登录")) { Task { await store.login(prev["id"].str) } }.buttonStyle(.link)
                    }
                }
            }
            if let prev, !prev["checks"].array.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    HStack { Text(L.text("配置检查")).font(.headline); Spacer(); if prev["status"].str != "checking" { Button(L.text("重新检查")) { Task { await store.checkAgent(prev["id"].str) } }.buttonStyle(.link) } else { Text(L.text("检查中…")).font(.caption).foregroundStyle(.secondary) } }
                    CheckList(agent: prev)
                }
                .padding(12)
                .background(Color.soft, in: RoundedRectangle(cornerRadius: Radius.control))
            }
            DisclosureGroup(L.text("高级设置"), isExpanded: Binding(get: { advanced || draft["prompt"].truthy || draft["commandPath"].truthy }, set: { advanced = $0 })) {
                VStack(alignment: .leading, spacing: 12) {
                    if k["commandPath"].truthy {
                        FormField(L.text("命令路径")) { TextField(k["commandPath"]["detected"].truthy ? k["commandPath"]["detected"].str : k["commandPath"]["placeholder"].str, text: str("commandPath")).textFieldStyle(.roundedBorder).font(.system(.body, design: .monospaced)) }
                    }
                    FormField(L.text("自定义提示词"), hint: L.text("放在数字员工指令前面一起注入（Claude Code 和 Pi 走系统提示，Codex 走开发者指令）。")) {
                        TextArea(text: str("prompt"), minHeight: 70, maxHeight: 160, label: L.text("自定义提示词"))
                    }
                    if !store.envAuth(draft["kind"].str, draft["auth"].str) { envField(nil) }
                }
                .padding(.top, 8)
            }
            // A sheet: the style set on the main window does not reach it.
            .disclosureGroupStyle(.row)
        }
    }

    @ViewBuilder private func inputField(_ f: JSON, _ prev: JSON?) -> some View {
        let key = f["key"].str
        let name = L.catalogText(f["label"].str)
        let label = name + (f["required"].truthy ? "" : L.text("（可选）"))
        if f["type"].str == "select" {
            FormField(label, hint: L.catalogText(f["help"].str)) {
                Picker(name, selection: str(key)) { ForEach(f["options"].array, id: \.self) { o in Text(o[1].str).tag(o[0].str) } }.labelsHidden()
            }
        } else if f["type"].str == "secret" {
            let saved = prev?["secretsSet"].strings.contains(key) == true
            FormField(label, hint: L.catalogText(f["help"].str)) {
                SecureField(saved ? L.text("已保存，留空表示不修改") : f["placeholder"].str, text: Binding(get: { secrets[key] ?? "" }, set: { secrets[key] = $0 })).textFieldStyle(.roundedBorder)
            }
        } else {
            FormField(label, hint: L.catalogText(f["help"].str)) { TextField(L.catalogText(f["placeholder"].str), text: str(key)).textFieldStyle(.roundedBorder) }
        }
    }

    /// The environment lines: the whole form of an auth set up by its environment (Claude's custom
    /// API, Pi's API keys: its example and template from the server), else an advanced setting.
    private func envField(_ auth: JSON?) -> some View {
        let template = auth?["template"].str ?? ""
        // A line with a name and no value keeps the saved value: there are such lines when the
        // values could not be read.
        let hint = valuesUnread
            ? L.text("只写变量名的行保留原值；删掉整行就移除。")
            : L.text("每行一个 KEY=value，可以直接贴 export 行；写 KEY= 表示清空。")
        return FormField(label: L.text("环境变量"), hint: hint, accessory: {
            if !template.isEmpty {
                Button(L.text("填入模板")) { Task { await insertTemplate() } }
                    .buttonStyle(.link)
                    .help(L.text("把模板中还没有填写的变量加到末尾，已填写的不变"))
            }
        }) {
            TextArea(text: str("envText"),
                     placeholder: auth?["placeholder"].str ?? "",
                     minHeight: auth != nil ? 155 : 70, maxHeight: 200, mono: true, label: L.text("环境变量"))
        }
    }

    /// Janus is local first: an agent's environment shows every value, its token included, read
    /// from this Mac's service when the editor opens (`GET /api/agents/{id}/env`). The text
    /// opened with names in place of private values; it changes only if nobody typed meanwhile.
    private func showSavedValues() async {
        let id = draft["id"].str
        guard !id.isEmpty, draft["env"].object.values.contains(.null) else { return }
        guard let text = await store.savedEnvText(id) else { valuesUnread = true; return }
        if draft["envText"] == saved["envText"] { draft["envText"] = text }
        saved["envText"] = text
    }

    /// The auth's template brought into the environment text by the service: only the variables
    /// the text does not set yet, after what is there.
    private func insertTemplate() async {
        do {
            draft["envText"] = try await store.envTemplate(text: draft["envText"], kind: draft["kind"], auth: draft["auth"])
        } catch { store.fail(error) }
    }

    /// Keep pasted credentials with the Agent type and auth form where they were entered.
    private func environment(for kind: String, auth: String) -> JSON {
        let current = EnvDrafts.place(kind: draft["kind"].str, envAuth: store.envAuth(draft["kind"].str, draft["auth"].str))
        let next = EnvDrafts.place(kind: kind, envAuth: store.envAuth(kind, auth))
        return envDrafts.move(draft["envText"], from: current, to: next)
    }

    @ViewBuilder private func importPreview(_ k: JSON) -> some View {
        if let problem = previewProblem {
            ProblemNote(problem: problem, store: store, here: "agents")
        } else if let p = preview {
            if p["files"].array.isEmpty && p["env"].array.isEmpty {
                Note(text: L.text("在 \(p["source"].str) 没有找到 \(k["name"].str) 的配置。"), tone: .amber) {
                    if !showSource { Button(L.text("更改来源")) { showSource = true } }
                }
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    HStack { Text(verbatim: L.text("从 \(L.tilde(p["source"].str)) 复制")).fontWeight(.semibold); if !showSource { Button(L.text("更改")) { showSource = true }.buttonStyle(.link) } }
                    ForEach(p["files"].array, id: \.self) { f in HStack { Text(f["file"].str).font(.system(.caption, design: .monospaced)); Text(f["note"].str).font(.caption).foregroundStyle(.secondary) } }
                    ForEach(p["env"].array, id: \.self) { e in HStack { Text("$" + e["name"].str).font(.system(.caption, design: .monospaced)); Text(L.text("shell 环境变量")).font(.caption).foregroundStyle(.secondary) } }
                }
                .padding(10)
                .background(Color.soft, in: RoundedRectangle(cornerRadius: Radius.control))
            }
        } else {
            Text(L.text("正在检查本机配置…")).font(.callout).foregroundStyle(.secondary)
        }
    }

    /// Switching type keeps the name the person typed and the prompt.
    private func pickType(_ v: String) {
        guard v != draft["kind"].str else { return }
        let k = store.kind(v)
        let oldKind = store.kind(draft["kind"].str)
        let keepName = draft["name"].truthy && draft["name"].str != oldKind?["name"].str
        let auth = k?["auths"][0]["id"] ?? ""
        var d: JSON = ["kind": JSON(v), "auth": auth, "name": keepName ? draft["name"] : (k?["name"] ?? ""), "api": "openai-completions", "prompt": draft["prompt"], "envText": environment(for: v, auth: auth.str)]
        if idTouched { d["newId"] = draft["newId"] }
        draft = d
        preview = nil
        showSource = false
    }

    /// Saving always checks: the editor closes and the card shows the check (or the login) as it runs.
    private func save() {
        saving = true
        var body = draft
        for (k, v) in secrets where !v.isEmpty { body[k] = JSON(v) }
        Task {
            do {
                let agent = try await store.save(.agents, body)
                let id = agent["id"].str
                let auth = store.kind(agent["kind"].str)?["auths"].array.first { $0["id"].str == agent["auth"].str && $0["login"].truthy }
                store.show(L.text("已保存 \(agent["name"].str)，正在检查配置"))
                dismiss()
                if auth != nil && store.agent(id)?["loggedIn"].truthy != true { await store.login(id) } else { await store.checkAgent(id) }
            } catch { store.fail(error) }
            saving = false
        }
    }
}
