import AppKit
import SwiftUI

// The assistant's pane of Settings (Settings › 助理): only what the person set — its name, its
// sources and how often it organizes what they bring, and the model, consent, the levels of
// autonomy and deleting everything. When the brief is written is on its own page, with what it
// wrote (`AssistantPages`).
// @project-doc docs/architecture/20261031-frontend.md#assistant

/// The sources: each with how much it holds and when it last collected (or why it could not), a
/// switch, and its own settings; buttons to add each kind.
struct AssistantSources: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let sources = view["sources"].array
        SectionTitle(title: L.text("信息源"), count: sources.count) {
            Button(L.text("现在看一遍")) { Task { await store.collectAssistant() } }
                .disabled(sources.isEmpty)
                .help(L.text("马上从各个信息源收一遍新内容；平时系统通知每分钟、其他每 15 分钟自动收一次"))
            Menu {
                Button(L.text("文件夹…")) { addFolder() }
                Button(view["sessions"]["add"].str) { Task { await store.addAssistantSource(["kind": "sessions"]) } }
                    .disabled(sources.contains { $0["kind"].str == "sessions" })
                Button(L.text("系统通知")) { Task { await store.addAssistantSource(["kind": "notifications"]) } }
                    .disabled(sources.contains { $0["kind"].str == "notifications" })
            } label: {
                Label(L.text("添加"), systemImage: "plus")
            }
            .fixedSize()
        }
        Text(L.text("都只读，系统通知每分钟看一遍，其他每 15 分钟看一遍，写简报和整理前也看一遍。会话只取你自己说的话；系统通知要给 Janus 完整磁盘访问，只读你选了档的应用。"))
            .font(.caption).foregroundStyle(.secondary)
        Card { AssistantOrganizeRow(store: store, setup: view["setup"]) }
        AssistantProactive(store: store, setup: view["setup"])
        if sources.isEmpty {
            EmptyNote(L.text("还没有信息源。从「添加」加一个。"))
        }
        // A card is its source, whatever its line says: collecting rewrites the line, and must not
        // build the card anew under the person's hand.
        ForEach(sources, id: \.["id"].str) { s in AssistantSourceCard(store: store, source: s) }
    }

    private func addFolder() {
        let p = NSOpenPanel()
        p.canChooseDirectories = true
        p.canChooseFiles = false
        p.prompt = L.text("加为信息源")
        guard p.runModal() == .OK, let url = p.url else { return }
        Task { await store.addAssistantSource(["kind": "folder", "path": JSON(url.path)]) }
    }
}

/// One source: its name, what it holds, its switch, and what it reads.
struct AssistantSourceCard: View {
    let store: AppStore
    let source: JSON

    var body: some View {
        let id = source["id"].str
        Card(tint: source["error"].string == nil ? nil : Tone.red.color) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: icon).foregroundStyle(.secondary).accessibilityHidden(true)
                Text(source["name"].str).font(.headline)
                Spacer()
                Toggle(L.text("读这个信息源"), isOn: Binding(get: { source["enabled"].truthy }, set: { on in
                    Task { await store.updateAssistantSource(id, ["enabled": JSON(on)]) }
                }))
                .toggleStyle(.switch).labelsHidden().controlSize(.small)
                MoreMenu {
                    if source["kind"].str == "folder" {
                        Button(L.text("在 Finder 中显示")) { NSWorkspace.shared.open(URL(fileURLWithPath: source["path"].str)) }
                    }
                    Divider()
                    Button(L.text("移除…"), role: .destructive) { Task { await store.removeAssistantSource(source) } }
                }
            }
            Text(source["line"].str).font(.callout).foregroundStyle(source["error"].string == nil ? Color.secondary : Tone.red.color)
                .fixedSize(horizontal: false, vertical: true)
            switch source["kind"].str {
            case "folder":
                Text(L.tilde(source["path"].str)).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
                Toggle(isOn: Binding(get: { source["organize"].truthy }, set: { on in
                    Task { await store.updateAssistantSource(id, ["organize": JSON(on)]) }
                })) {
                    Text(L.text("允许提整理方案（每次都要你逐项批准）"))
                }
                .toggleStyle(.checkbox).font(.callout)
            case "sessions":
                SessionFolders(store: store, source: source)
            default:
                NotificationApps(store: store, source: source)
            }
        }
    }

    private var icon: String {
        switch source["kind"].str {
        case "folder": "folder"
        case "sessions": "terminal"
        default: "bell"
        }
    }
}

/// What a sessions source reads, each to remove: Janus's own chats and team runs first (the
/// server's `janus` rows; one left out can be added back), then the folders, with a button to add
/// another: any agent's root, a second profile's (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`,
/// `PI_CODING_AGENT_DIR`) or the records themselves. The server works out whose it is and where
/// the records are; the words come from it.
// @project-doc docs/domains/20261202-assistant.md#sources
struct SessionFolders: View {
    let store: AppStore
    let source: JSON

    var body: some View {
        let records = source["records"].array
        let janus = source["janus"].array
        VStack(alignment: .leading, spacing: 2) {
            ForEach(janus.filter { $0["on"].truthy }, id: \.self) { j in
                HStack(spacing: 6) {
                    Text(j["label"].str).font(.caption).foregroundStyle(.secondary)
                    Spacer(minLength: 4)
                    IconButton(symbol: "minus.circle", label: L.text("不再读这些会话"), size: 10, color: .secondary,
                               help: L.text("不再读这些会话，从它们收进来的内容一起删掉")) {
                        Task { await saveJanus(janus.filter { $0["on"].truthy && $0 != j }) }
                    }
                }
            }
            ForEach(records, id: \.self) { r in
                HStack(spacing: 6) {
                    Text(verbatim: "\(r["agent"].str)：\(L.tilde(r["path"].str))").font(.caption).foregroundStyle(.secondary)
                        .lineLimit(1).truncationMode(.middle).textSelection(.enabled)
                    Spacer(minLength: 4)
                    IconButton(symbol: "minus.circle", label: L.text("不再读这个目录"), size: 10, color: .secondary,
                               help: L.text("不再读这个目录，从它收进来的内容一起删掉")) {
                        Task { await save(records.filter { $0 != r }) }
                    }
                }
            }
            HStack {
                Text(L.text("多个账号或 profile 时，把它们的目录也加进来")).font(.caption).foregroundStyle(.secondary)
                Spacer()
                ForEach(janus.filter { !$0["on"].truthy }, id: \.self) { j in
                    Button(L.text("加回「\(j["label"].str)」")) { Task { await saveJanus(janus.filter { $0["on"].truthy || $0 == j }) } }
                }
                Button(L.text("添加目录…")) { add(records) }
                    .help(pick)
            }
            .padding(.top, 4)
        }
    }

    private var pick: String { store.assistant?["sessions"]["pick"].str ?? "" }

    private func add(_ records: [JSON]) {
        let p = NSOpenPanel()
        p.canChooseDirectories = true
        p.canChooseFiles = false
        // Profiles live in hidden folders (~/.claude-work, ~/.codex-2).
        p.showsHiddenFiles = true
        p.directoryURL = URL(fileURLWithPath: NSHomeDirectory())
        p.message = pick
        p.prompt = L.text("添加")
        guard p.runModal() == .OK, let url = p.url else { return }
        // A new folder goes without its agent: the server works it out.
        Task { await save(records + [["path": JSON(url.path)]]) }
    }

    private func saveJanus(_ on: [JSON]) async {
        await store.updateAssistantSource(source["id"].str, ["janus": JSON.array(on.map { $0["of"] })])
    }

    private func save(_ records: [JSON]) async {
        await store.updateAssistantSource(source["id"].str, ["records": JSON.array(records.map { ["of": $0["of"], "path": $0["path"]] })])
    }
}

/// The apps Notification Center has notifications of, right on the notifications card, each in a
/// tier picked from a menu (off, collect, judge, judge in the quiet hours too) and saved at once;
/// above them what each tier does and what judging sends where, in the server's words. Read when
/// the card shows; when they can't be read, why, and the way to the permission.
// @project-doc docs/architecture/20261031-frontend.md#assistant
struct NotificationApps: View {
    let store: AppStore
    let source: JSON
    @Local private var all = false
    private static let shown = 8

    var body: some View {
        let id = source["id"].str
        let read = store.notificationApps[id]
        let tierOf = Dictionary(source["apps"].array.map { ($0["app"].str, $0["tier"].str) }, uniquingKeysWith: { a, _ in a })
        let tiers = store.assistant?["setup"]["tiers"].array ?? []
        VStack(alignment: .leading, spacing: 4) {
            if let error = read?["error"].string {
                Text(error).font(.callout).foregroundStyle(Tone.red.color).fixedSize(horizontal: false, vertical: true)
                HStack {
                    Button(L.text("打开权限设置")) { store.openSettings(.permissions) }
                    Button(L.text("再读一次")) { Task { await store.loadNotificationApps(id) } }
                }
            } else if let apps = read?["apps"].array {
                Text(store.assistant?["setup"]["tierNote"].str ?? "")
                    .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                if let line = read?["line"].string {
                    Text(line).font(.caption).foregroundStyle(.secondary)
                }
                let names = apps.map { $0["app"].str }
                let counts = Dictionary(apps.map { ($0["app"].str, $0["count"].int ?? 0) }, uniquingKeysWith: { a, _ in a })
                ForEach(all ? names : Array(names.prefix(Self.shown)), id: \.self) { app in
                    HStack {
                        Text(verbatim: "\(app) · \(counts[app] ?? 0)").font(.callout)
                        Spacer(minLength: 8)
                        Picker(app, selection: Binding(get: { tierOf[app] ?? "off" }, set: { t in
                            Task { await store.setNotificationTier(source, app, t) }
                        })) {
                            ForEach(tiers, id: \.self) { t in Text(t["label"].str).tag(t["tier"].str) }
                        }
                        .labelsHidden().fixedSize()
                    }
                }
                if names.count > Self.shown {
                    Button(all ? L.text("收起") : L.text("展开全部（\(names.count)）")) { all.toggle() }.buttonStyle(.link).font(.caption)
                }
            } else {
                ProgressView().controlSize(.small)
            }
        }
        .task(id: id) { await store.loadNotificationApps(id) }
    }
}

/// Settings › 助理: its name, then the sources, or the model and privacy. The view is the
/// assistant's own (`GET /api/assistant`), read when the pane shows if the page has not yet.
// @project-doc docs/architecture/20261031-frontend.md#assistant
struct AssistantSettingsPane: View {
    let store: AppStore

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                if let view = store.assistant {
                    Text(L.text("只有你自己定的：叫它什么、读哪些地方、多久整理一次、用哪个模型。什么时候写简报在助理的页面上。"))
                        .font(.callout).foregroundStyle(.secondary)
                    Card { AssistantNameRow(store: store, name: view["setup"]["name"].str, shown: view["name"].str) }
                    Picker(L.text("设置的页面"), selection: Binding(get: { store.assistantSettingsTab }, set: { store.assistantSettingsTab = $0 })) {
                        ForEach(AssistantSettingsTab.allCases) { t in Text(t.title).tag(t) }
                    }
                    .pickerStyle(.segmented).labelsHidden().fixedSize()
                    switch store.assistantSettingsTab {
                    case .sources: AssistantSources(store: store, view: view)
                    case .model: AssistantSettings(store: store, view: view)
                    case .weixin: AssistantWeixin(store: store, w: view["weixin"])
                    }
                } else {
                    ProgressView().frame(maxWidth: .infinity)
                }
            }
            .padding(20)
        }
        .task { if store.assistant == nil { await store.loadAssistant() } }
    }
}

/// How often the assistant looks over what its sources brought in, between briefs: one of the
/// server's choices, saved as soon as it is picked.
struct AssistantOrganizeRow: View {
    let store: AppStore
    /// The view's `setup`: `organizeMinutes` and its `organizeChoices`.
    let setup: JSON

    var body: some View {
        let chosen = Binding(get: { setup["organizeMinutes"].int ?? 0 }, set: { m in Task { await store.setAssistantOrganize(minutes: m) } })
        SettingRow(title: L.text("整理新内容"), detail: L.text("看看新收进来的内容，找出你的偏好和习惯记进「关于我」，需要时提文件夹的整理方案；没有新内容就不调用模型。待办由简报来找。"), font: .body) {
            Picker(L.text("多久一次"), selection: chosen) {
                ForEach(setup["organizeChoices"].array, id: \.self) { c in Text(c["label"].str).tag(c["minutes"].int ?? 0) }
            }
            .labelsHidden().fixedSize()
        }
    }
}

/// What the person calls the assistant: the sidebar and its pages say it, and so does it. Empty
/// means the default, which the field shows greyed (`shown`).
struct AssistantNameRow: View {
    let store: AppStore
    /// What the person saved; empty for none.
    let name: String
    /// The name in use.
    let shown: String
    @Local private var draft = ""

    var body: some View {
        SettingRow(title: L.text("名字"), detail: L.text("侧栏和页面上都用这个名字，它自己也这么称呼自己；留空用默认的"), font: .body) {
            HStack {
                TextField(shown, text: $draft).textFieldStyle(.roundedBorder).frame(width: 200)
                    .onSubmit(save)
                Button(L.text("保存"), action: save).disabled(draft.trimmingCharacters(in: .whitespaces) == name)
            }
        }
        .onAppear { draft = name }
        .onChange(of: name) { draft = name }
    }

    private func save() {
        Task { await store.setAssistantName(draft) }
    }
}

/// The model, consent, what the assistant may do on its own, and deleting all it keeps.
struct AssistantSettings: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let setup = view["setup"]
        SectionTitle(title: L.text("模型"))
        Card { AssistantModelForm(store: store, setup: setup) }
        SectionTitle(title: L.text("它能做什么"))
        Card(padding: 6) {
            ForEach(view["levels"].array, id: \.self) { r in
                HStack(spacing: 10) {
                    Text(r["level"].str).font(.caption.monospaced()).foregroundStyle(.secondary).frame(width: 24, alignment: .leading)
                    Text(r["action"].str)
                    Spacer()
                    Text(r["text"].str).foregroundStyle(.secondary)
                    if r["locked"].truthy { Image(systemName: "lock").font(.caption).foregroundStyle(.secondary).accessibilityLabel(L.text("固定")) }
                }
                .padding(.horizontal, 8).padding(.vertical, 5)
            }
        }
        SectionTitle(title: L.text("隐私"))
        Card {
            SettingRow(title: L.text("同意读取并发给模型"),
                       detail: setup["consented"].string.map { L.text("\($0) 同意的；撤回后助理停下。") + setup["withdrawNote"].str } ?? L.text("还没同意，助理不收集也不干活")) {
                if setup["consented"].string != nil {
                    Button(L.text("撤回")) { Task { await store.assistantConsent(false) } }
                } else {
                    Button(L.text("同意")) { Task { await store.assistantConsent(true) } }
                }
            }
            Divider()
            SettingRow(title: L.text("删除助理的全部数据"), detail: L.text("设置、密钥、信息源、收进来的内容、记忆、待办、对话和日志")) {
                Button(L.text("全部删除…"), role: .destructive) { Task { await store.forgetAssistant() } }
            }
        }
    }
}
