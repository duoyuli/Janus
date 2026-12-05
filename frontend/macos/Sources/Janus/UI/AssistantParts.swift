import AppKit
import SwiftUI

// The assistant's context (上下文): what it reads, the wiki it writes from that, and what it did,
// each source with its own settings (the notifications source with what it judged today and when
// it judges), and how often it organizes what they bring into the wiki. Its name, model, privacy
// and WeChat are in its settings sheet (`AssistantSettingsSheet`).
// @project-doc docs/architecture/20261031-frontend.md#assistant

/// 上下文: three cards in the order things flow (the sources, the wiki, the operations log), each
/// with the server's line (`context`), and the chosen one's part under them.
struct AssistantContextPage: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        PageHeader(title: L.text("上下文"), subtitle: L.text("它读哪些地方、从中记住了什么、因此做了什么"))
        HStack(spacing: 8) {
            ForEach(AssistantContext.allCases) { part in
                if part != AssistantContext.allCases.first {
                    Image(systemName: "arrow.right").font(.caption).foregroundStyle(.tertiary).accessibilityHidden(true)
                }
                AssistantContextStep(part: part, line: view["context"][part.rawValue].str, chosen: store.assistantContext == part) {
                    withAnimation(Motion.quick) { store.assistantContext = part }
                }
            }
        }
        switch store.assistantContext {
        case .sources: AssistantSources(store: store, view: view)
        case .wiki: AssistantWiki(store: store, view: view)
        case .log: AssistantLog(store: store, view: view)
        }
    }
}

/// One card of the context page: its part, the server's line about it, and whether it is shown.
struct AssistantContextStep: View {
    let part: AssistantContext
    let line: String
    let chosen: Bool
    let pick: () -> Void
    @Local private var hovered = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 10)
        Button(action: pick) {
            HStack(spacing: 10) {
                Image(systemName: part.symbol).font(.title3).foregroundStyle(chosen ? Color.accent : Color.secondary)
                    .frame(width: 26).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 1) {
                    Text(part.title).font(.callout.weight(.semibold))
                    Text(line).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 12).padding(.vertical, 9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(chosen ? Color.accent.opacity(0.1) : Color.card, in: shape)
            .overlay(shape.strokeBorder(chosen ? Color.accent.opacity(0.5) : hovered ? Color.secondary.opacity(0.4) : Color.line))
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .onHover { hovered = $0 }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(part.title)，\(line)")
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
    }
}

/// The line a part of the context page starts with: what it is, and what can be done there.
struct AssistantContextLead<Actions: View>: View {
    let text: String
    @ViewBuilder var actions: Actions

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(text).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            actions
        }
    }
}

/// 信息源: one column of the sources, each a card whose own settings open under it, headed by how
/// many it reads with the ways to add one and to read them all now right beside.
struct AssistantSources: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let sources = view["sources"].array
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(L.text("在读")).font(.display(.title3)).accessibilityAddTraits(.isHeader)
                Text(verbatim: "\(sources.count)").font(.callout.monospacedDigit()).foregroundStyle(.secondary)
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
                Button(L.text("现在看一遍")) { Task { await store.collectAssistant() } }
                    .disabled(sources.isEmpty)
                    .help(L.text("马上从各个信息源收一遍新内容；平时系统通知每分钟、其他每 15 分钟自动收一次"))
                Spacer(minLength: 0)
            }
            Text(L.text("都只读，系统通知每分钟看一遍，其他每 15 分钟看一遍，写简报和整理前也看一遍。会话只取你自己说的话；系统通知要给 Janus 完整磁盘访问，只读你选了档的应用。"))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if sources.isEmpty {
                EmptyNote(L.text("还没有信息源。从「添加」加一个。"))
            }
            // A card is its source, whatever its line says: collecting rewrites the line, and must not
            // build the card anew under the person's hand.
            ForEach(sources, id: \.["id"].str) { s in AssistantSourceCard(store: store, source: s) }
        }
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

/// One source: its name, what it holds and its switch, always (the notifications source also with
/// what it judged today); what it reads (a folder's path and whether it may propose changes, a
/// sessions source's folders, the notification apps' tiers and proactive judging) under it once
/// opened (`AppStore.assistantSourcesOpen`). The notification apps are read as the
/// card shows, open or not, so its line and the tiers are current when it opens.
struct AssistantSourceCard: View {
    let store: AppStore
    let source: JSON

    var body: some View {
        let id = source["id"].str
        let open = store.assistantSourcesOpen.contains(id)
        Card(tint: source["error"].string == nil ? nil : Tone.red.color) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Button { withAnimation(Motion.quick) { toggle(id) } } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                            .rotationEffect(.degrees(open ? 90 : 0))
                        Image(systemName: icon).foregroundStyle(.secondary).accessibilityHidden(true)
                        Text(source["name"].str).font(.headline).lineLimit(1).truncationMode(.middle)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(open ? L.text("收起它的设置") : L.text("展开它的设置：读什么、读多少"))
                .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                Spacer(minLength: 4)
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
            if source["kind"].str == "notifications", let seen = store.assistant?["seen"], let line = seen["line"].string {
                Text(line).font(.callout).fixedSize(horizontal: false, vertical: true)
                if let f = seen["failure"].string {
                    Text(f).font(.callout).foregroundStyle(Tone.red.color).fixedSize(horizontal: false, vertical: true)
                }
            }
            if open {
                Divider()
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
                    Divider()
                    AssistantProactive(store: store, setup: store.assistant?["setup"] ?? .null, caption: store.assistant?["seen"]["caption"].str ?? "")
                }
            }
        }
        .task(id: id) { if source["kind"].str == "notifications" { await store.loadNotificationApps(id) } }
    }

    private func toggle(_ id: String) {
        if store.assistantSourcesOpen.contains(id) { store.assistantSourcesOpen.remove(id) } else { store.assistantSourcesOpen.insert(id) }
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
/// tier picked from a menu (off, collect, judge) and saved at once;
/// above them what each tier does and what judging sends where, in the server's words. Read when
/// its card shows (`AssistantSourceCard`); when they can't be read, why, and the way to the permission.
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
    }
}

/// How often the assistant looks over what its sources brought in, between briefs, for what to
/// write into the wiki: one of the server's choices, saved as soon as it is picked. It heads the
/// wiki part, as the step from the sources to what it writes.
struct AssistantOrganizeRow: View {
    let store: AppStore
    /// The view's `setup`: `organizeMinutes` and its `organizeChoices`.
    let setup: JSON

    var body: some View {
        let chosen = Binding(get: { setup["organizeMinutes"].int ?? 0 }, set: { m in Task { await store.setAssistantOrganize(minutes: m) } })
        SettingRow(title: L.text("整理新内容"), detail: L.text("看看新收进来的内容，把值得长期记住的写进「另一个我」的 Wiki，需要时提文件夹的整理方案；没有新内容就不调用模型。跟进由简报来找。"), font: .body) {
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
                Button(L.text("保存"), action: save).disabled(draft.trimmingCharacters(in: .whitespaces) == name).fixedSize()
            }
        }
        .onAppear { draft = name }
        .onChange(of: name) { draft = name }
    }

    private func save() {
        Task { await store.setAssistantName(draft) }
    }
}

/// The model, consent, and deleting all it keeps.
struct AssistantSettings: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let setup = view["setup"]
        SectionTitle(title: L.text("模型"))
        Card { AssistantModelForm(store: store, setup: setup) }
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
            SettingRow(title: L.text("删除助理的全部数据"), detail: L.text("设置、密钥、信息源、收进来的内容、Wiki、跟进、对话和日志")) {
                Button(L.text("全部删除…"), role: .destructive) { Task { await store.forgetAssistant() } }
            }
        }
    }
}
