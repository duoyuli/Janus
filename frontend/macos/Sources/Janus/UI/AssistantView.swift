import SwiftUI

/// The personal assistant's page: setting it up (the model, then consent to send what the sources
/// hold to it), then its home: the conversation, with what waits for approval and the todos
/// beside it. What it wrote (the briefs, 关于我, what it did) has a
/// page each; what the person set (name, sources, model) is in Settings › 助理. Everything shown is the server's view
/// (`GET /api/assistant`); the page only lays it out and sends what the person does.
// @project-doc docs/architecture/20261031-frontend.md#assistant
struct AssistantView: View {
    let store: AppStore

    var body: some View {
        let a = store.assistant ?? .null
        let step = a["setup"]["step"].string
        Group {
            if store.assistant == nil {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if step == "model" || step == "consent" {
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        PageHeader(title: store.assistantName, subtitle: L.text("读你这台电脑上的信息，每天写简报、记待办、提整理方案"))
                        AssistantSetup(store: store, view: a)
                    }
                    .padding(24).frame(maxWidth: 860, alignment: .leading).frame(maxWidth: .infinity)
                }
            } else if store.assistantPage == .home {
                // The same frame as a chat and a workspace: a column in the middle of the window,
                // the conversation as a card with the field at its foot, the rail beside it as
                // wide as a workspace's Loops.
                VStack(alignment: .leading, spacing: 20) {
                    header(a)
                    HStack(alignment: .top, spacing: 24) {
                        AssistantConversation(store: store, view: a)
                        ScrollView { AssistantRail(store: store, view: a) }
                            .frame(width: 270)
                    }
                    .frame(maxHeight: .infinity)
                }
                .padding(24)
                .frame(maxWidth: 980, maxHeight: .infinity, alignment: .topLeading)
                .frame(maxWidth: .infinity)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 16) {
                        // A button of the usual size, not a link: it is how the person gets back.
                        Button { store.assistantPage = .home } label: { Label(store.assistantName, systemImage: "chevron.left") }
                            .buttonStyle(.bordered).controlSize(.large)
                        page(a)
                    }
                    .padding(24).frame(maxWidth: 860, alignment: .leading).frame(maxWidth: .infinity)
                }
            }
        }
        .navigationTitle(store.assistantName)
        .sheet(isPresented: Binding(get: { store.assistantProposal != nil }, set: { if !$0 { store.assistantProposal = nil } })) {
            if let p = a["today"]["proposals"].array.first(where: { $0["id"].str == store.assistantProposal }) {
                AssistantProposalSheet(store: store, proposal: p) { store.assistantProposal = nil }
            } else {
                // Decided meanwhile (or from another window): nothing left to approve.
                VStack(spacing: 12) {
                    Text(L.text("这个方案已经处理过了")).foregroundStyle(.secondary)
                    Button(L.text("关闭")) { store.assistantProposal = nil }
                }
                .padding(24).frame(width: 360)
            }
        }
        .task { await store.loadAssistant() }
    }

    /// The home page's head: what the assistant watches, and its pages. When it writes the brief is
    /// on the briefs page; its settings are in Settings like the rest.
    private func header(_ a: JSON) -> some View {
        PageHeader(title: store.assistantName, subtitle: a["glance"].str) {
            HStack(spacing: 16) {
                ForEach([AssistantPage.memory, .briefs, .seen, .log], id: \.self) { p in
                    Button(p.title) { store.assistantPage = p }.buttonStyle(.link)
                }
            }
        }
    }

    @ViewBuilder private func page(_ a: JSON) -> some View {
        switch store.assistantPage {
        case .briefs: AssistantBriefs(store: store, view: a)
        case .memory: AssistantMemory(store: store, view: a)
        case .seen: AssistantSeen(store: store, view: a)
        case .log: AssistantLog(store: store, view: a)
        case .home: EmptyView()
        }
    }
}

/// The conversation: the person's messages and the replies, by day, each reply with what it kept
/// (to take back right there); the field to write in stays at the bottom. A reply takes as long as
/// the assistant's wake.
struct AssistantConversation: View {
    let store: AppStore
    let view: JSON
    @Local private var sending = false

    var body: some View {
        let messages = view["messages"].array
        Card(padding: 0, spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 12) {
                        if messages.isEmpty {
                            Text(L.text("跟它说说你的事，让它记下；或者让它整理，比如「这周我答应过谁什么事？」"))
                                .foregroundStyle(.secondary).padding(.top, 8)
                        }
                        ForEach(Array(messages.enumerated()), id: \.element["id"].str) { i, m in
                            if i == 0 || messages[i - 1]["day"] != m["day"] {
                                Text(m["day"].str).font(.caption).foregroundStyle(.secondary).frame(maxWidth: .infinity)
                            }
                            AssistantMessage(store: store, message: m)
                        }
                        if let w = view["working"].string {
                            HStack(spacing: 8) { ProgressView().controlSize(.small); Text(w).font(.callout).foregroundStyle(.secondary) }
                        } else if let f = view["failure"].string {
                            Note(text: L.text("上次没做成：\(f)"), tone: .red)
                        }
                        Color.clear.frame(height: 1).id("end")
                    }
                    .padding(.horizontal, 16).padding(.vertical, 14)
                }
                .frame(maxHeight: .infinity)
                .onAppear {
                    if let id = store.assistantFocus {
                        proxy.scrollTo(id, anchor: .center)
                        store.assistantFocus = nil
                    } else {
                        proxy.scrollTo("end", anchor: .bottom)
                    }
                }
                .onChange(of: messages.count) { withAnimation { proxy.scrollTo("end", anchor: .bottom) } }
            }
            Divider()
            let empty = !drafting
            Composer(text: Binding(get: { store.assistantDraft }, set: { store.assistantDraft = $0 }),
                     images: Binding(get: { store.assistantImages }, set: { store.assistantImages = $0 }),
                     placeholder: L.text("补充信息、让它整理，或者问点什么…"), disabled: sending || !view["talkable"].truthy, minHeight: 44) { send() } footer: {
                Text(L.text("你说的它会记进「关于我」，随时能改")).font(.caption).foregroundStyle(.secondary)
                Spacer()
                Button(L.text("清空对话")) {
                    if confirm(L.text("清空和助理的对话？"), L.text("对话里的消息都删掉，之后问它时不再带上；它已经记下的「关于我」、待办和简报都留着。"), ok: L.text("清空")) {
                        Task { await store.clearAssistantMessages() }
                    }
                }
                .disabled(sending || messages.isEmpty)
                .help(L.text("删掉对话里的消息，之后问它时不再带上"))
                Button(L.text("发送")) { send() }.buttonStyle(.primary).disabled(sending || empty || !view["talkable"].truthy)
            }
            .padding(12)
        }
        .frame(maxHeight: .infinity)
        // While a draft waits in the field, say so every 30 seconds: no judgment starts under it.
        .task(id: drafting) {
            while drafting, !Task.isCancelled {
                await store.assistantTyping()
                try? await Task.sleep(for: .seconds(25))
            }
        }
    }

    private var drafting: Bool {
        !store.assistantDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !store.assistantImages.isEmpty
    }

    private func send() {
        let text = store.assistantDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        let images = store.assistantImages
        guard !text.isEmpty || !images.isEmpty, !sending else { return }
        sending = true
        store.assistantDraft = ""
        store.assistantImages = []
        Task {
            // Not answered: what was written comes back to the field, unless something new is there.
            if !(await store.askAssistant(text, images: images)) && store.assistantDraft.isEmpty && store.assistantImages.isEmpty {
                store.assistantDraft = text
                store.assistantImages = images
            }
            sending = false
        }
    }
}

/// One message: the person's on the right; a reply on the left, with what it kept under it; what
/// it told unasked, or what was held for the person, as a card with its parts.
struct AssistantMessage: View {
    let store: AppStore
    let message: JSON

    var body: some View {
        if message["parts"].isNull {
            plain
        } else {
            HStack {
                AssistantTellCard(store: store, kind: message["kind"].str, parts: message["parts"]).help(message["at"].str)
                Spacer(minLength: 80)
            }
        }
    }

    private var plain: some View {
        let mine = message["kind"].str == "user"
        return HStack {
            if mine { Spacer(minLength: 80) }
            VStack(alignment: .leading, spacing: 8) {
                let images = message["images"].array
                if !images.isEmpty { AssistantImages(store: store, images: images) }
                if !message["text"].str.isEmpty {
                    if mine { Text(message["text"].str).textSelection(.enabled) } else { MarkdownText(text: message["text"].str) }
                }
                let kept = message["kept"].array
                if !kept.isEmpty {
                    FlowLayout(spacing: 6) {
                        ForEach(kept, id: \.["id"].str) { k in
                            HStack(spacing: 6) {
                                Text(verbatim: "\(k["label"].str) · ").foregroundStyle(.secondary)
                                    + Text(k["text"].str).foregroundStyle(k["undone"].truthy ? .secondary : .primary)
                                if k["undone"].truthy {
                                    Text(L.text("已撤销")).foregroundStyle(.secondary)
                                } else if k["canUndo"].truthy {
                                    Button(L.text("撤销")) { Task { await store.undoAssistant(k["id"].str) } }.buttonStyle(.link)
                                }
                            }
                            .font(.caption)
                            .strikethrough(k["undone"].truthy)
                            .padding(.horizontal, 8).padding(.vertical, 3)
                            .overlay(Capsule().strokeBorder(Color.line))
                        }
                    }
                }
                AssistantMessageVia(message: message)
            }
            .padding(10)
            .background(mine ? Color.accent.opacity(0.12) : Color.card, in: RoundedRectangle(cornerRadius: 10))
            .overlay { if !mine { RoundedRectangle(cornerRadius: 10).strokeBorder(Color.line) } }
            .help(message["at"].str)
            if !mine { Spacer(minLength: 80) }
        }
    }
}

/// The pictures sent with a message, small, read from the service (`images[].url`); a click
/// shows one large.
struct AssistantImages: View {
    let store: AppStore
    let images: [JSON]

    var body: some View {
        HStack(spacing: 6) {
            ForEach(Array(images.enumerated()), id: \.offset) { i, img in
                AssistantImage(store: store, url: img["url"].str, n: i + 1)
            }
        }
    }
}

private struct AssistantImage: View {
    let store: AppStore
    let url: String
    let n: Int
    @Local private var data: Data?
    @Local private var thumb: NSImage?
    @Local private var open = false

    var body: some View {
        Button { open = true } label: { Thumb(image: thumb, size: 96) }
            .buttonStyle(.plain).help(L.text("看大图")).accessibilityLabel(L.text("第 \(n) 张图片"))
            .disabled(data == nil)
            .popover(isPresented: $open) {
                if let data, let image = NSImage(data: data) {
                    Image(nsImage: image).resizable().scaledToFit().frame(maxWidth: 720, maxHeight: 560).padding(8)
                }
            }
            .task(id: url) {
                guard let d = try? await store.api.data(url) else { return }
                data = d
                thumb = await Task.detached(priority: .userInitiated) { Thumbnails.make(d, side: 96) }.value
            }
    }
}

/// Beside the conversation, from the top: what waits for approval and the todos. The briefs and
/// what it saw have their own pages: either here would push the todos out of sight.
struct AssistantRail: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let t = view["today"]
        VStack(alignment: .leading, spacing: 18) {
            if view["sources"].array.isEmpty {
                EmptyState(title: L.text("还没有信息源"), detail: L.text("加一个文件夹、Agent 会话或系统通知，助理才有东西可读。"), tint: .accent) {
                    Button(L.text("去加信息源")) { store.assistantSettingsTab = .sources; store.openSettings(.assistant) }.buttonStyle(.primary)
                }
            }
            let proposals = t["proposals"].array
            if !proposals.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    SectionTitle(title: L.text("等你处理"), waiting: proposals.count)
                    ForEach(proposals, id: \.["id"].str) { p in
                        Card(padding: 12, tint: Tone.amber.color) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(p["title"].str).font(.headline)
                                Text(L.text("\(p["source"].str) · \(p["changes"].array.count) 项改动 · \(p["at"].str)")).font(.caption).foregroundStyle(.secondary)
                            }
                            Button(L.text("看看再批")) { store.assistantProposal = p["id"].str }.buttonStyle(.primary)
                        }
                    }
                }
            }
            todos(t["todos"].array)
        }
    }

    private func todos(_ todos: [JSON]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            SectionTitle(title: L.text("待办"), count: todos.filter { !$0["done"].truthy }.count)
            if todos.isEmpty {
                EmptyNote(L.text("没有待办。助理发现你答应了别人的事会记在这里。"))
            }
            ForEach(todos, id: \.["id"].str) { todo in
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Toggle(isOn: Binding(get: { todo["done"].truthy }, set: { on in Task { await store.tickAssistantTodo(todo["id"].str, done: on) } })) {
                        // The due time under the text: the rail is narrow.
                        VStack(alignment: .leading, spacing: 2) {
                            Text(todo["text"].str).strikethrough(todo["done"].truthy).foregroundStyle(todo["done"].truthy ? .secondary : .primary)
                                .fixedSize(horizontal: false, vertical: true)
                            if let due = todo["due"].string {
                                Text(due).font(.caption).foregroundStyle(todo["overdue"].truthy ? Tone.red.color : .secondary)
                            }
                        }
                    }
                    .toggleStyle(.checkbox)
                    Spacer(minLength: 4)
                    IconButton(symbol: "xmark", label: L.text("删掉这条待办"), size: 9, color: .secondary) {
                        Task { await store.dropAssistantTodo(todo["id"].str) }
                    }
                }
                .font(.callout)
            }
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
                Text(L.text("助理用你自己的模型接口，支持三种格式：OpenAI Chat Completions（OpenAI、OpenRouter、DeepSeek 和本机的模型服务大多用它）、OpenAI Responses 和 Anthropic Messages。"))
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
    @Local private var saving = false

    /// The format picked, as the server words it.
    private var chosen: JSON { setup["apis"].array.first { $0["api"].str == api } ?? .null }

    private var dirty: Bool {
        api != setup["api"].str || baseUrl != setup["baseUrl"].str || model != setup["model"].str || !key.isEmpty
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SettingRow(title: L.text("接口类型"), font: .body) {
                Picker(L.text("接口类型"), selection: $api) {
                    ForEach(setup["apis"].array, id: \.self) { a in Text(a["label"].str).tag(a["api"].str) }
                }
                .labelsHidden().fixedSize()
            }
            SettingRow(title: L.text("接口地址"), detail: chosen["detail"].str, font: .body) {
                TextField(chosen["urlHint"].str, text: $baseUrl)
                    .textFieldStyle(.roundedBorder).frame(width: 320)
            }
            SettingRow(title: L.text("模型"), font: .body) {
                TextField(chosen["modelHint"].str, text: $model)
                    .textFieldStyle(.roundedBorder).frame(width: 320)
            }
            SettingRow(title: L.text("密钥"), detail: L.text("存在本机，只在助理干活时交给它"), font: .body) {
                SecureField(setup["keySet"].truthy ? L.text("已保存，留空不改") : L.text("API 密钥"), text: $key)
                    .textFieldStyle(.roundedBorder).frame(width: 320)
            }
            HStack {
                Spacer()
                if setup["consented"].string != nil && setup["keySet"].truthy && !setup["model"].str.isEmpty {
                    if let testing = store.assistantTesting {
                        // A running count, so the person sees how fast the model answers.
                        TimelineView(.periodic(from: testing, by: 0.1)) { ctx in
                            Text(L.text("正在试连… \(String(format: "%.1f", ctx.date.timeIntervalSince(testing))) 秒"))
                                .font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                        }
                    } else if let tried = store.assistantTest {
                        Text(tried["text"].str).font(.callout).foregroundStyle(tried["ok"].truthy ? Tone.green.color : Tone.red.color)
                            .lineLimit(2).textSelection(.enabled)
                    }
                    Button(L.text("试连")) { Task { await store.testAssistant() } }
                        .disabled(dirty || store.assistantTesting != nil)
                        .help(L.text("让模型回一句话，看设置对不对、有多快"))
                }
                Button(L.text("保存")) {
                    saving = true
                    Task {
                        var body: JSON = ["api": JSON(api), "baseUrl": JSON(baseUrl), "model": JSON(model)]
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
            Text(L.text("想更私密，就用本机的模型服务（一般是 OpenAI Chat Completions 格式的地址）。"))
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

/// A proposal to change a folder, as a form sheet: each change with a box to keep or leave it out,
/// what approving never does, and the answers: 「不用了」 drops the proposal, the main action makes
/// only the ticked changes; Cancel (Esc) closes it undecided.
// @project-doc docs/domains/20261202-assistant.md#folder_changes
struct AssistantProposalSheet: View {
    let store: AppStore
    let proposal: JSON
    /// After the person answered.
    var answered: () -> Void = {}
    @Local private var left: Set<Int> = []
    @Local private var busy = false

    var body: some View {
        let changes = proposal["changes"].array
        let picked = changes.map { $0["index"].int ?? 0 }.filter { !left.contains($0) }
        SheetLayout(title: proposal["title"].str, subtitle: "\(proposal["source"].str) · \(proposal["at"].str)") {
            VStack(alignment: .leading, spacing: 10) {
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
                Text(L.text("批准时按文件夹现在的样子再查一遍；做完可以在「它做过的事」里撤销。")).font(.caption).foregroundStyle(.secondary)
            }
        } footer: {
            SheetActions(primary: picked.count == changes.count ? L.text("全部批准") : L.text("批准选中的 \(picked.count) 项"),
                         busy: busy, disabled: picked.isEmpty,
                         secondary: (L.text("不用了"), { Task { busy = true; await store.dismissProposal(proposal["id"].str); busy = false; answered() } })) {
                Task { busy = true; await store.approveProposal(proposal["id"].str, changes: picked); busy = false; answered() }
            }
        }
        .frame(minWidth: 560, idealWidth: 600, minHeight: 360, idealHeight: 480)
    }
}
