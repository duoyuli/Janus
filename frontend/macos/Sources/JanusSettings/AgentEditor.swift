import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Add or edit an Agent: its kind, how it signs in, its credentials and environment, who takes over
/// when its quota is out, the runtime's command and the custom prompt.
package struct AgentEditor: View {
    let store: AppStore
    let agents: AgentsStore
    @Local var draft: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var secrets: [String: String] = [:]
    @Local private var envDrafts = EnvDrafts()
    /// What importing the local configuration would copy, or why it could not be read.
    @Local private var preview: Loadable<JSON> = .loading
    @Local private var saving = false
    @Local private var idTouched = false
    @Local private var showSource = false
    @Local private var advanced = false
    /// The saved private values could not be read: their lines are names alone, which keep them.
    @Local private var valuesUnread = false

    /// The draft as opened, to tell whether Cancel would throw edits away.
    @Local private var saved: JSON

    package init(store: AppStore, agents: AgentsStore, draft: JSON) {
        self.store = store
        self.agents = agents
        _draft = Local(initialValue: draft)
        _saved = Local(initialValue: draft)
    }

    /// The suggested ID fills in by itself, so it does not count as an edit.
    private var dirty: Bool {
        func edits(_ j: JSON) -> JSON { var o = j.object; o["newId"] = nil; return .object(o) }
        return edits(draft) != edits(saved) || (idTouched && !draft["id"].truthy) || secrets.values.contains { !$0.isEmpty }
    }

    package var body: some View {
        let editing = draft["id"].truthy
        let k = store.kind(draft["kind"].str) ?? [:]
        let prev = editing ? store.agent(draft["id"].str) : nil
        SheetLayout(title: editing ? L.text("编辑 \(prev?["name"].str ?? k["name"].str)") : L.text("添加 Agent"),
                    subtitle: L.catalogText(k["desc"].str)) {
            Face(Person(id: "", name: "", agentKind: draft["kind"].str), size: 40)
        } content: {
            form(k, prev, editing)
        } footer: {
            SheetActions(primary: editing ? L.text("保存") : L.text("创建"), dirty: dirty, busy: saving,
                         help: L.text("保存后自动检查：运行组件、凭据、启动、会话，再真回一句话，进度在它那一行里看。")) { save() }
        }
        .frame(minWidth: 580, idealWidth: 640, minHeight: 480, idealHeight: 660)
        .onAppear { agents.agentEditorEnv = draft["envText"].str }
        .task { await showSavedValues() }
        .onChange(of: draft["envText"].str) { agents.agentEditorEnv = draft["envText"].str }
        .onDisappear { agents.agentEditorEnv = nil }
        .task(id: "\(draft["kind"].str)|\(draft["source"].str)|\(draft["auth"].str)", debounce: .milliseconds(250)) {
            guard AuthMethod(rawValue: draft["auth"].str) == .import else { return }
            preview = .loading
            if let read = await Loadable.read(L.text("读不到本机配置"), { try await agents.localConfig(kind: draft["kind"].str, source: draft["source"].str) }) { preview = read }
        }
        .task(id: "\(draft["kind"].str)|\(draft["name"].str)", debounce: .milliseconds(200)) {
            // Readable id = folder name, suggested from type and name until the user types their own.
            guard !editing, !idTouched else { return }
            if let id = await agents.suggestedAgentId(kind: draft["kind"].str, name: draft["name"].str), !idTouched { draft["newId"] = id }
        }
    }

    private func str(_ k: String) -> Binding<String> { Binding(get: { draft[k].str }, set: { draft[k] = JSON($0) }) }

    @ViewBuilder private func form(_ k: JSON, _ prev: JSON?, _ editing: Bool) -> some View {
        VStack(alignment: .leading, spacing: 18) {
            // What this kind of Agent can't do in Janus, as the server words it (`note` of the kind).
            if k["note"].truthy { Note(text: L.catalogText(k["note"].str)) }
            if !editing {
                FormField(L.text("哪一种")) {
                    ChoiceField(L.text("哪一种"), choices: store.meta["kinds"].array.map { t in
                        Choice(id: t["id"].str, title: L.catalogText(t["name"].str), detail: L.catalogText(t["desc"].str), agentKind: t["id"].str)
                    }, chosen: draft["kind"].str, pick: pickType)
                }
            }
            HStack(alignment: .top, spacing: 12) {
                FormField(L.text("名称")) {
                    TextField(L.catalogText(k["name"].str), text: str("name")).field().accessibilityLabel(L.text("名称"))
                }
                FormField("ID", hint: store.meta["agentsDir"].str + "/" + (editing ? draft["id"].str : draft["newId"].str)) {
                    if editing { TextField("ID", text: .constant(draft["id"].str)).field().disabled(true).font(.mono) }
                    else {
                        TextField("ID", text: Binding(get: { draft["newId"].str }, set: { draft["newId"] = JSON($0); idTouched = !$0.isEmpty }), prompt: Text(verbatim: "codex"))
                            .field().font(.mono)
                    }
                }
            }
            signIn(k, prev)
            if let prev, !prev["checks"].array.isEmpty { check(prev) }
            standIn
            DisclosureGroup(L.text("高级设置"), isExpanded: Binding(get: { advanced || draft["prompt"].truthy || draft["commandPath"].truthy }, set: { advanced = $0 })) {
                VStack(alignment: .leading, spacing: 18) {
                    if k["commandPath"].truthy {
                        FormField(L.text("命令路径")) {
                            TextField(k["commandPath"]["detected"].truthy ? k["commandPath"]["detected"].str : k["commandPath"]["placeholder"].str, text: str("commandPath"))
                                .field().font(.mono).accessibilityLabel(L.text("命令路径"))
                        }
                    }
                    FormField(L.text("自定义提示词"), hint: L.text("放在数字员工指令前面一起注入（Claude Code 和 Pi 走系统提示，Codex 走开发者指令）。")) {
                        TextArea(text: str("prompt"), minHeight: 70, maxHeight: 160, label: L.text("自定义提示词"))
                    }
                    if !store.envAuth(draft["kind"].str, draft["auth"].str) { envField(nil) }
                }
                .padding(.top, 10)
            }
            // A sheet: the style set on the main window does not reach it.
            .disclosureGroupStyle(.row)
        }
    }

    /// How it signs in, and what that way needs.
    @ViewBuilder private func signIn(_ k: JSON, _ prev: JSON?) -> some View {
        let auths = k["auths"].array
        if let auth = auths.first(where: { $0["id"].str == draft["auth"].str }) ?? auths.first {
            FormField(L.text("认证"), hint: L.catalogText(auth["desc"].str)) {
                Segmented(auths.map { $0["id"].str }, selection: Binding(get: { auth["id"].str }, set: { next in
                    draft["envText"] = environment(for: draft["kind"].str, auth: next)
                    draft["auth"] = JSON(next)
                }), label: L.text("认证")) { id in L.catalogText(auths.first { $0["id"].str == id }?["label"].str ?? id) }
            }
            if AuthMethod(rawValue: auth["id"].str) == .import {
                if showSource { ForEach(auth["fields"].array, id: \.self) { f in inputField(f, prev) } }
                importPreview(k)
            } else if auth["env"].truthy {
                envField(auth)
            } else {
                ForEach(auth["fields"].array, id: \.self) { f in inputField(f, prev) }
            }
            if auth["login"].truthy, let prev, prev["loginLine"].exists {
                HStack(spacing: 10) {
                    Text(prev["loginLine"]["text"].str).font(.note).foregroundStyle(Color.dim)
                    if let start = prev["loginLine"]["button"].string {
                        Button(start) { Task { await agents.login(prev["id"].str) } }.buttonStyle(.textLink).font(.note)
                    }
                }
            }
        }
    }

    private func check(_ prev: JSON) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(L.text("配置检查")).font(.ui(13, .semibold))
                Spacer()
                if let hint = CheckHint(prev["checkHint"]) {
                    if hint.check { Button(hint.text) { Task { await agents.checkAgent(prev["id"].str) } }.buttonStyle(.textLink) }
                    else { Text(hint.text).foregroundStyle(Color.dim) }
                }
            }
            .font(.note)
            CheckList(agent: prev)
        }
        .inset()
    }

    /// Who goes on when its quota is out: nobody before the person is asked, or another Agent at
    /// once. One of the same kind can take the session itself over, so those come first.
    // @project-doc docs/domains/20261031-run_lifecycle.md#quota
    @ViewBuilder private var standIn: some View {
        let others = store.agents.filter { $0["id"].str != draft["id"].str }
        let same = others.filter { $0["kind"] == draft["kind"] }, rest = others.filter { $0["kind"] != draft["kind"] }
        if !others.isEmpty {
            FormField(L.text("额度用完时"), hint: L.text("停下的只是用它的人。换成别的以后，数字员工和团队预设不变。")) {
                ChoiceField(L.text("额度用完时"), choices: [Choice(id: "", title: L.text("先问我"), detail: L.text("停下来等你选换成谁，或者处理好额度"))]
                    + same.map { Choice(id: $0["id"].str, title: L.text("换成 \($0["name"].str)"), detail: L.text("同一种，尽量接着原来的会话做"), agentKind: $0["kind"].str) }
                    + rest.map { Choice(id: $0["id"].str, title: L.text("换成 \($0["name"].str)"), detail: L.text("另开会话，带上之前做到哪里"), agentKind: $0["kind"].str) },
                    chosen: draft["standIn"].str) { draft["standIn"] = JSON($0) }
            }
        }
    }

    @ViewBuilder private func inputField(_ f: JSON, _ prev: JSON?) -> some View {
        let key = f["key"].str
        let name = L.catalogText(f["label"].str)
        let label = name + (f["required"].truthy ? "" : L.text("（可选）"))
        FormField(label, hint: L.catalogText(f["help"].str)) {
            switch FieldType.of(f) {
            case .select:
                ChoiceField(name, choices: f["options"].array.map { Choice(id: $0[0].str, title: L.catalogText($0[1].str)) }, chosen: draft[key].str) { draft[key] = JSON($0) }
            case .secret:
                let saved = prev?["secretsSet"].strings.contains(key) == true
                SecureField(saved ? L.text("已保存，留空表示不修改") : L.catalogText(f["placeholder"].str), text: Binding(get: { secrets[key] ?? "" }, set: { secrets[key] = $0 }))
                    .field().accessibilityLabel(name)
            case .text:
                TextField(L.catalogText(f["placeholder"].str), text: str(key)).field().accessibilityLabel(name)
            }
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
                    .buttonStyle(.textLink).font(.note)
                    .help(L.text("把模板中还没有填写的变量加到末尾，已填写的不变"))
            }
        }) {
            TextArea(text: str("envText"),
                     placeholder: L.catalogText(auth?["placeholder"].str ?? ""),
                     minHeight: auth != nil ? 155 : 70, maxHeight: 200, mono: true, label: L.text("环境变量"))
        }
    }

    /// Janus is local first: an agent's environment shows every value, its token included, read
    /// from this Mac's service when the editor opens (`GET /api/agents/{id}/env`). The text
    /// opened with names in place of private values; it changes only if nobody typed meanwhile.
    private func showSavedValues() async {
        let id = draft["id"].str
        guard !id.isEmpty, draft["env"].object.values.contains(.null) else { return }
        guard let text = await agents.savedEnvText(id) else { valuesUnread = true; return }
        if draft["envText"] == saved["envText"] { draft["envText"] = text }
        saved["envText"] = text
    }

    /// The auth's template brought into the environment text by the service: only the variables
    /// the text does not set yet, after what is there.
    private func insertTemplate() async {
        do {
            draft["envText"] = try await agents.envTemplate(text: draft["envText"], kind: draft["kind"], auth: draft["auth"])
        } catch { store.fail(error) }
    }

    /// Keep pasted credentials with the Agent type and auth form where they were entered.
    private func environment(for kind: String, auth: String) -> JSON {
        let current = EnvDrafts.place(kind: draft["kind"].str, envAuth: store.envAuth(draft["kind"].str, draft["auth"].str))
        let next = EnvDrafts.place(kind: kind, envAuth: store.envAuth(kind, auth))
        return envDrafts.move(draft["envText"], from: current, to: next)
    }

    @ViewBuilder private func importPreview(_ k: JSON) -> some View {
        if let problem = preview.problem {
            ProblemNote(problem: problem, store: store, here: .agents)
        } else if let p = preview.value {
            if p["files"].array.isEmpty && p["env"].array.isEmpty {
                Note(text: L.text("在 \(p["source"].str) 没有找到 \(k["name"].str) 的配置。"), tone: .amber) {
                    if !showSource { Button(L.text("更改来源")) { showSource = true }.buttonStyle(.fill).controlSize(.small) }
                }
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 10) {
                        Text(verbatim: L.text("从 \(L.tilde(p["source"].str)) 复制")).font(.ui(13, .semibold))
                        if !showSource { Button(L.text("更改")) { showSource = true }.buttonStyle(.textLink) }
                    }
                    ForEach(p["files"].array, id: \.self) { f in copied(f["file"].str, L.catalogText(f["note"].str)) }
                    ForEach(p["env"].array, id: \.self) { e in copied("$" + e["name"].str, L.text("shell 环境变量")) }
                }
                .font(.note)
                .inset()
            }
        } else {
            Text(L.text("正在检查本机配置…")).font(.note).foregroundStyle(Color.dim)
        }
    }

    private func copied(_ what: String, _ note: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(what).font(.mono)
            Text(note).foregroundStyle(Color.faint)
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
        if draft["standIn"].truthy { d["standIn"] = draft["standIn"] }
        if idTouched { d["newId"] = draft["newId"] }
        draft = d
        preview = .loading
        showSource = false
    }

    /// Saving always checks: the editor closes and the Agent's row shows the check (or the login) as it runs.
    private func save() {
        var body = draft
        for (k, v) in secrets where !v.isEmpty { body[k] = JSON(v) }
        $saving.run {
            do {
                let agent = try await store.save(.agents, body)
                let id = agent["id"].str
                store.show(L.text("已保存 \(agent["name"].str)，正在检查配置"))
                dismiss()
                // Not signed in (or a sign-in under way), as the server's phase says: sign in first, which checks after.
                if let phase = store.agent(id).flatMap(AgentPhase.of), [.loggedOut, .loggingIn].contains(phase) { await agents.login(id) } else { await agents.checkAgent(id) }
            } catch { store.fail(error) }
        }
    }
}
