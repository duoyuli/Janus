import SwiftUI

/// The personal assistant's page: setting it up (the model, then consent to send what the sources
/// hold to it), then its parts as tabs. Everything shown is the server's view
/// (`GET /api/assistant`); the page only lays it out and sends what the person does.
// @project-doc docs/architecture/20261031-frontend.md#assistant
struct AssistantView: View {
    let store: AppStore

    var body: some View {
        let a = store.assistant ?? .null
        let step = a["setup"]["step"].string
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                PageHeader(title: L.text("助理"), subtitle: L.text("读你这台电脑上的信息，每天写简报、记待办、提整理方案")) {
                    if step != "model" && step != "consent" { headerActions(a) }
                }
                if store.assistant == nil {
                    ProgressView().frame(maxWidth: .infinity)
                } else if step == "model" || step == "consent" {
                    AssistantSetup(store: store, view: a)
                } else {
                    status(a)
                    Picker(L.text("助理的页面"), selection: Binding(get: { store.assistantTab }, set: { store.assistantTab = $0 })) {
                        ForEach(AssistantTab.allCases) { t in Text(t.title).tag(t) }
                    }
                    .pickerStyle(.segmented).labelsHidden().fixedSize()
                    switch store.assistantTab {
                    case .today: AssistantToday(store: store, view: a)
                    case .chat: AssistantChat(store: store, view: a)
                    case .sources: AssistantSources(store: store, view: a)
                    case .memory: AssistantMemory(store: store, view: a)
                    case .log: AssistantLog(store: store, entries: a["log"].array, empty: L.text("还没有记录。助理做的每件事都记在这里。"))
                    case .settings: AssistantSettings(store: store, view: a)
                    }
                }
            }
            .padding(24)
            .frame(maxWidth: 860, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(L.text("助理"))
        .task { await store.loadAssistant() }
    }

    @ViewBuilder private func headerActions(_ a: JSON) -> some View {
        HStack(spacing: 8) {
            Button(L.text("现在收集")) { Task { await store.collectAssistant() } }
                .help(L.text("马上从各个信息源收一遍新内容；平时每 15 分钟自动收一次"))
            Button(L.text("现在写简报")) { Task { await store.assistantBrief() } }
                .buttonStyle(.primary)
                .disabled(a["working"].string != nil || a["sources"].array.isEmpty)
                .help(L.text("先收一遍新内容，再写今天的简报"))
        }
    }

    /// What it is doing now, or why the last try failed.
    @ViewBuilder private func status(_ a: JSON) -> some View {
        if let w = a["working"].string {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(w).font(.callout).foregroundStyle(.secondary)
            }
        } else if let f = a["failure"].string {
            Note(text: L.text("上次没做成：\(f)"), tone: .red)
        }
    }
}

/// The first two steps: the model, then consent. The third (sources) is the sources tab.
struct AssistantSetup: View {
    let store: AppStore
    let view: JSON
    /// Back at the model from the consent step.
    @Local private var editModel = false

    var body: some View {
        let step = view["setup"]["step"].str
        let steps = [("model", L.text("选模型")), ("consent", L.text("同意读取")), ("sources", L.text("加信息源"))]
        let at = steps.firstIndex { $0.0 == step } ?? 0
        HStack(spacing: 14) {
            ForEach(Array(steps.enumerated()), id: \.offset) { i, s in
                HStack(spacing: 5) {
                    Text(i < at ? "✓" : "\(i + 1)")
                        .font(.caption.weight(.bold))
                        .frame(width: 18, height: 18)
                        .background((i < at ? Tone.green.color : i == at ? Color.accent : Color.secondary).opacity(0.18), in: Circle())
                    Text(s.1).foregroundStyle(i == at ? .primary : .secondary)
                }
            }
        }
        if step == "model" || editModel {
            Card {
                Text(L.text("先选一个模型")).font(.headline)
                Text(L.text("助理用你自己的模型接口：OpenAI 兼容的（OpenAI、OpenRouter、DeepSeek、本机的模型服务）或 Anthropic 的。"))
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                AssistantModelForm(store: store, setup: view["setup"]) { editModel = false }
            }
        } else {
            AssistantConsent(store: store, setup: view["setup"]) { editModel = true }
        }
    }
}

/// The model the assistant uses: the kind of endpoint, its address, the model and the key. The
/// key is never shown again once saved; an empty field keeps it.
struct AssistantModelForm: View {
    let store: AppStore
    let setup: JSON
    /// After the server has the settings saved.
    var saved: () -> Void = {}
    @Local private var api = "openai"
    @Local private var baseUrl = ""
    @Local private var model = ""
    @Local private var key = ""
    @Local private var briefAt = ""
    @Local private var saving = false

    private var dirty: Bool {
        api != setup["api"].str || baseUrl != setup["baseUrl"].str || model != setup["model"].str || !key.isEmpty || briefAt != setup["briefAt"].str
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SettingRow(title: L.text("接口类型"), font: .body) {
                Picker(L.text("接口类型"), selection: $api) {
                    Text(L.text("OpenAI 兼容")).tag("openai")
                    Text(verbatim: "Anthropic").tag("anthropic")
                }
                .labelsHidden().fixedSize()
            }
            SettingRow(title: L.text("接口地址"), detail: api == "anthropic" ? L.text("留空用 https://api.anthropic.com") : L.text("一般以 /v1 结尾，留空用 https://api.openai.com/v1"), font: .body) {
                TextField(api == "anthropic" ? "https://api.anthropic.com" : "https://api.openai.com/v1", text: $baseUrl)
                    .textFieldStyle(.roundedBorder).frame(width: 320)
            }
            SettingRow(title: L.text("模型"), font: .body) {
                TextField(api == "anthropic" ? "claude-sonnet-5-5" : "gpt-5", text: $model)
                    .textFieldStyle(.roundedBorder).frame(width: 320)
            }
            SettingRow(title: L.text("密钥"), detail: L.text("存在本机，只在助理干活时交给它"), font: .body) {
                SecureField(setup["keySet"].truthy ? L.text("已保存，留空不改") : L.text("API 密钥"), text: $key)
                    .textFieldStyle(.roundedBorder).frame(width: 320)
            }
            SettingRow(title: L.text("每天的简报"), detail: L.text("几点写，留空不写"), font: .body) {
                TextField("08:30", text: $briefAt).textFieldStyle(.roundedBorder).frame(width: 80)
            }
            HStack {
                Spacer()
                if setup["consented"].string != nil && setup["keySet"].truthy && !setup["model"].str.isEmpty {
                    Button(L.text("试连")) { Task { await store.testAssistant() } }
                        .disabled(dirty)
                        .help(L.text("让模型回一句话，看设置对不对"))
                }
                Button(L.text("保存")) {
                    saving = true
                    Task {
                        var body: JSON = ["api": JSON(api), "baseUrl": JSON(baseUrl), "model": JSON(model), "briefAt": JSON(briefAt)]
                        if !key.isEmpty { body["key"] = JSON(key) }
                        if await store.saveAssistantSettings(body) { key = "" }
                        saving = false
                    }
                }
                .buttonStyle(.primary)
                .disabled(saving || !dirty || model.trimmingCharacters(in: .whitespaces).isEmpty || (!setup["keySet"].truthy && key.isEmpty))
            }
        }
        .onAppear(perform: reset)
        .onChange(of: setup) { reset(); saved() }
    }

    private func reset() {
        api = setup["api"].str.isEmpty ? "openai" : setup["api"].str
        baseUrl = setup["baseUrl"].str
        model = setup["model"].str
        briefAt = setup["briefAt"].str
    }
}

/// The second step: what reading the sources means, and the person's choice.
struct AssistantConsent: View {
    let store: AppStore
    let setup: JSON
    let editModel: () -> Void

    var body: some View {
        Card(tint: Tone.amber.color) {
            Text(L.text("助理会读到很多隐私")).font(.headline)
            VStack(alignment: .leading, spacing: 6) {
                ForEach([
                    L.text("你给它的信息源（文件夹、和编码 Agent 的对话、系统通知）里有大量私人内容。"),
                    L.text("它干活时会把读到的内容发给你配置的模型接口：\(setup["baseUrl"].str.isEmpty ? L.text("默认地址") : setup["baseUrl"].str)。"),
                    L.text("收进来的内容存在本机的 Janus 数据库里，不加密；随时可以在「设置」里全部删掉。"),
                    L.text("它只会读、记、提方案：改你的文件夹要你逐项批准，没有发消息、删除、付款的能力。"),
                ], id: \.self) { line in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(verbatim: "·").foregroundStyle(.secondary)
                        Text(line).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            .font(.callout)
            Text(L.text("想更私密，就用本机的模型服务（OpenAI 兼容的地址）。"))
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Button(L.text("改模型设置")) { editModel() }
                    .help(L.text("回到上一步"))
                Spacer()
                Button(L.text("我知道了，同意")) { Task { await store.assistantConsent(true) } }
                    .buttonStyle(.primary)
            }
        }
    }
}

/// Today: the brief, proposals waiting for approval, todos, and what the assistant did today.
struct AssistantToday: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let t = view["today"]
        if view["sources"].array.isEmpty {
            Card(tint: .accent) {
                Text(L.text("还没有信息源")).font(.headline)
                Text(L.text("加一个文件夹、Agent 会话或系统通知，助理才有东西可读。")).foregroundStyle(.secondary)
                Button(L.text("去加信息源")) { store.assistantTab = .sources }.buttonStyle(.primary)
            }
        }
        let proposals = t["proposals"].array
        if !proposals.isEmpty {
            SectionTitle(title: L.text("等你审批"), waiting: proposals.count)
            ForEach(proposals, id: \.["id"].str) { p in AssistantProposalCard(store: store, proposal: p) }
        }
        SectionTitle(title: L.text("今天的简报"), note: t["brief"]["at"].str)
        Card {
            if let text = t["brief"]["text"].string {
                MarkdownText(text: text)
            } else {
                Text(view["setup"]["briefAt"].str.isEmpty ? L.text("还没有简报。点「现在写简报」写一份。") : L.text("还没有简报，每天 \(view["setup"]["briefAt"].str) 自动写。"))
                    .foregroundStyle(.secondary)
            }
        }
        let todos = t["todos"].array
        SectionTitle(title: L.text("待办"), count: todos.filter { !$0["done"].truthy }.count)
        Card(padding: todos.isEmpty ? 14 : 6) {
            if todos.isEmpty {
                Text(L.text("没有待办。助理发现你答应了别人的事会记在这里。")).foregroundStyle(.secondary)
            }
            ForEach(todos, id: \.self) { todo in
                HStack(spacing: 8) {
                    Toggle(isOn: Binding(get: { todo["done"].truthy }, set: { on in Task { await store.tickAssistantTodo(todo["id"].str, done: on) } })) {
                        Text(todo["text"].str).strikethrough(todo["done"].truthy).foregroundStyle(todo["done"].truthy ? .secondary : .primary)
                    }
                    .toggleStyle(.checkbox)
                    Spacer()
                    if let due = todo["due"].string {
                        Text(due).font(.caption).foregroundStyle(todo["overdue"].truthy ? Tone.red.color : .secondary)
                    }
                    IconButton(symbol: "xmark", label: L.text("删掉这条待办"), size: 10, color: .secondary) {
                        Task { await store.dropAssistantTodo(todo["id"].str) }
                    }
                }
                .padding(.horizontal, 8).padding(.vertical, 4)
            }
        }
        let done = t["done"].array
        if !done.isEmpty {
            SectionTitle(title: L.text("今天替你做的"))
            AssistantLog(store: store, entries: done, empty: "")
        }
    }
}

/// A proposal to change a folder: each change with a box to keep or leave it out, what approving
/// never does, and the two answers. Approving makes only the ticked changes.
// @project-doc docs/domains/20261202-assistant.md#folder_changes
struct AssistantProposalCard: View {
    let store: AppStore
    let proposal: JSON
    @Local private var left: Set<Int> = []
    @Local private var busy = false

    var body: some View {
        let changes = proposal["changes"].array
        let picked = changes.map { $0["index"].int ?? 0 }.filter { !left.contains($0) }
        Card(tint: Tone.amber.color) {
            HStack(alignment: .firstTextBaseline) {
                Text(proposal["title"].str).font(.headline)
                Pill(L.text("等你审批"), .amber)
                Spacer()
                Text("\(proposal["source"].str) · \(proposal["at"].str)").font(.caption).foregroundStyle(.secondary)
            }
            if !proposal["why"].str.isEmpty {
                Text(proposal["why"].str).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Text(L.text("会改的（\(picked.count)/\(changes.count)）")).font(.subheadline.weight(.semibold))
            VStack(alignment: .leading, spacing: 4) {
                ForEach(changes, id: \.self) { c in
                    let i = c["index"].int ?? 0
                    Toggle(isOn: Binding(get: { !left.contains(i) }, set: { on in if on { left.remove(i) } else { left.insert(i) } })) {
                        HStack(spacing: 6) {
                            Image(systemName: c["kind"].str == "mkdir" ? "folder.badge.plus" : "arrow.right.doc.on.clipboard")
                                .foregroundStyle(.secondary).accessibilityHidden(true)
                            Text(c["line"].str).font(.system(.callout, design: .monospaced)).textSelection(.enabled)
                        }
                    }
                    .toggleStyle(.checkbox)
                }
            }
            Text(L.text("不会动的")).font(.subheadline.weight(.semibold))
            VStack(alignment: .leading, spacing: 3) {
                ForEach(proposal["keeps"].array.map(\.str), id: \.self) { k in
                    Label(k, systemImage: "checkmark.shield").font(.callout).foregroundStyle(.secondary)
                }
            }
            HStack {
                Text(L.text("批准时按文件夹现在的样子再查一遍；做完可以在操作日志里撤销。")).font(.caption).foregroundStyle(.secondary)
                Spacer()
                Button(L.text("不用了")) { Task { busy = true; await store.dismissProposal(proposal["id"].str); busy = false } }
                Button(picked.count == changes.count ? L.text("全部批准") : L.text("批准选中的 \(picked.count) 项")) {
                    Task { busy = true; await store.approveProposal(proposal["id"].str, changes: picked); busy = false }
                }
                .buttonStyle(.primary)
                .disabled(busy || picked.isEmpty)
            }
        }
    }
}

/// The conversation: today's and the last days' messages, and a field to ask. A reply takes as
/// long as the assistant's wake.
struct AssistantChat: View {
    let store: AppStore
    let view: JSON
    @Local private var draft = ""
    @Local private var sending = false

    var body: some View {
        let messages = view["messages"].array
        VStack(alignment: .leading, spacing: 10) {
            if messages.isEmpty {
                Text(L.text("问它点什么，比如「这周我答应过谁什么事？」")).foregroundStyle(.secondary)
            }
            ForEach(messages, id: \.self) { m in
                let mine = m["kind"].str == "user"
                HStack {
                    if mine { Spacer(minLength: 80) }
                    VStack(alignment: mine ? .trailing : .leading, spacing: 4) {
                        Text(m["kind"].str == "brief" ? L.text("简报 · \(m["at"].str)") : m["at"].str).font(.caption).foregroundStyle(.secondary)
                        Group {
                            if mine { Text(m["text"].str).textSelection(.enabled) } else { MarkdownText(text: m["text"].str) }
                        }
                        .padding(10)
                        .background(mine ? Color.accent.opacity(0.12) : Color.card, in: RoundedRectangle(cornerRadius: 10))
                        .overlay { if !mine { RoundedRectangle(cornerRadius: 10).strokeBorder(Color.line) } }
                    }
                    if !mine { Spacer(minLength: 80) }
                }
            }
            if sending, let w = view["working"].string {
                HStack(spacing: 8) { ProgressView().controlSize(.small); Text(w).font(.callout).foregroundStyle(.secondary) }
            }
            Composer(text: $draft, placeholder: L.text("问助理…"), disabled: sending || !view["talkable"].truthy, minHeight: 44) { send() }
        }
    }

    private func send() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !sending else { return }
        sending = true
        draft = ""
        Task {
            if !(await store.askAssistant(text)) && draft.isEmpty { draft = text }
            sending = false
        }
    }
}
