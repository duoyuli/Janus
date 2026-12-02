import AppKit
import SwiftUI

// The assistant page's other tabs: its sources, what it keeps about the person, its log, and its
// settings (the model, consent, the levels of autonomy, deleting everything).
// @project-doc docs/architecture/20261031-frontend.md#assistant

/// The sources: each with how much it holds and when it last collected (or why it could not), a
/// switch, and its own settings; buttons to add each kind.
struct AssistantSources: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let sources = view["sources"].array
        SectionTitle(title: L.text("信息源"), count: sources.count) {
            Menu {
                Button(L.text("文件夹…")) { addFolder() }
                Button(L.text("Agent 会话（Claude Code、Codex）")) { Task { await store.addAssistantSource(["kind": "sessions"]) } }
                    .disabled(sources.contains { $0["kind"].str == "sessions" })
                Button(L.text("系统通知")) { Task { await store.addAssistantSource(["kind": "notifications"]) } }
                    .disabled(sources.contains { $0["kind"].str == "notifications" })
            } label: {
                Label(L.text("添加"), systemImage: "plus")
            }
            .fixedSize()
        }
        Text(L.text("都只读。会话只取你自己说的话；系统通知要给 Janus 完整磁盘访问，只读你勾选的应用。"))
            .font(.caption).foregroundStyle(.secondary)
        if sources.isEmpty {
            Card { Text(L.text("还没有信息源。从右上角加一个。")).foregroundStyle(.secondary) }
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

/// The folders a sessions source reads, each to remove, and a menu to add another: a second
/// profile's (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`), picked as the profile's own folder or the
/// records in it.
// @project-doc docs/domains/20261202-assistant.md#sources
struct SessionFolders: View {
    let store: AppStore
    let source: JSON

    var body: some View {
        let records = source["records"].array
        VStack(alignment: .leading, spacing: 2) {
            ForEach(records, id: \.self) { r in
                HStack(spacing: 6) {
                    Text(verbatim: "\(Self.agent(r["of"].str))：\(L.tilde(r["path"].str))").font(.caption).foregroundStyle(.secondary)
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
                Menu {
                    Button(L.text("Claude Code 的目录…")) { add("claude", records) }
                    Button(L.text("Codex 的目录…")) { add("codex", records) }
                } label: {
                    Text(L.text("添加目录"))
                }
                .fixedSize()
                .help(L.text("选 profile 的目录（CLAUDE_CONFIG_DIR、CODEX_HOME 指向的）或其中的 projects、sessions"))
            }
            .padding(.top, 4)
        }
    }

    static func agent(_ of: String) -> String { of == "claude" ? "Claude Code" : "Codex" }

    private func add(_ of: String, _ records: [JSON]) {
        let p = NSOpenPanel()
        p.canChooseDirectories = true
        p.canChooseFiles = false
        // Profiles live in hidden folders (~/.claude-work, ~/.codex-2).
        p.showsHiddenFiles = true
        p.directoryURL = URL(fileURLWithPath: NSHomeDirectory())
        p.message = L.text("选 \(Self.agent(of)) 的 profile 目录，或其中存会话记录的目录")
        p.prompt = L.text("添加")
        guard p.runModal() == .OK, let url = p.url else { return }
        Task { await save(records + [["of": JSON(of), "path": JSON(url.path)]]) }
    }

    private func save(_ records: [JSON]) async {
        await store.updateAssistantSource(source["id"].str, ["records": JSON.array(records.map { ["of": $0["of"], "path": $0["path"]] })])
    }
}

/// The apps Notification Center has notifications of, right on the notifications card: each
/// ticked one is read, and a tick is saved at once. Read when the card shows; when they can't be
/// read, why, and the way to the permission.
// @project-doc docs/architecture/20261031-frontend.md#assistant
struct NotificationApps: View {
    let store: AppStore
    let source: JSON
    @Local private var all = false
    private static let shown = 8

    var body: some View {
        let id = source["id"].str
        let read = store.notificationApps[id]
        let picked = Set(source["apps"].array.map(\.str))
        VStack(alignment: .leading, spacing: 4) {
            if let error = read?["error"].string {
                Text(error).font(.callout).foregroundStyle(Tone.red.color).fixedSize(horizontal: false, vertical: true)
                HStack {
                    Button(L.text("打开权限设置")) { store.openSettings(.permissions) }
                    Button(L.text("再读一次")) { Task { await store.loadNotificationApps(id) } }
                }
            } else if let apps = read?["apps"].array {
                Text(apps.isEmpty ? L.text("通知中心里还没有通知") : L.text("读哪些应用的通知（只读勾上的）"))
                    .font(.caption).foregroundStyle(.secondary)
                // The ones ticked stay in sight even when they have no notification left.
                let names = apps.map { $0["app"].str } + picked.sorted().filter { p in !apps.contains { $0["app"].str == p } }
                let counts = Dictionary(apps.map { ($0["app"].str, $0["count"].int ?? 0) }, uniquingKeysWith: { a, _ in a })
                ForEach(all ? names : Array(names.prefix(Self.shown)), id: \.self) { app in
                    Toggle(isOn: Binding(get: { picked.contains(app) }, set: { on in
                        let next = on ? picked.union([app]) : picked.subtracting([app])
                        Task { await store.updateAssistantSource(id, ["apps": JSON.array(next.sorted().map { JSON($0) })]) }
                    })) {
                        Text(verbatim: "\(app) · \(counts[app] ?? 0)").font(.callout)
                    }
                    .toggleStyle(.checkbox)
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

/// What the assistant keeps about the person: each entry to rewrite or delete, and its recent
/// changes, each of which can be undone.
struct AssistantMemory: View {
    let store: AppStore
    let view: JSON
    @Local private var editing: String?
    @Local private var text = ""

    var body: some View {
        let memory = view["memory"].array
        SectionTitle(title: L.text("关于我"), count: memory.count, note: L.text("助理自己记、自己改，你可以改、删、还原"))
        Card(padding: memory.isEmpty ? 14 : 6) {
            if memory.isEmpty {
                Text(L.text("还没有。助理读了信息源后，会把你的身份、工作、偏好这类长期的事记在这里。")).foregroundStyle(.secondary)
            }
            ForEach(memory, id: \.self) { m in
                let id = m["id"].str
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        if !m["topic"].str.isEmpty { Pill(m["topic"].str, .violet) }
                        if editing == id {
                            TextField(L.text("内容"), text: $text, axis: .vertical).textFieldStyle(.roundedBorder)
                                .onSubmit { save(id) }
                            Button(L.text("保存")) { save(id) }.buttonStyle(.primary)
                            Button(L.text("取消")) { editing = nil }
                        } else {
                            Text(m["text"].str).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                            Spacer()
                            IconButton(symbol: "pencil", label: L.text("改这条"), size: 11, color: .secondary) { text = m["text"].str; editing = id }
                            IconButton(symbol: "trash", label: L.text("删掉这条"), size: 11, color: .secondary) { Task { await store.dropAssistantMemory(id) } }
                        }
                    }
                    Text(L.text("\(m["updated"].str) · 依据 \(m["basis"].int ?? 0) 条")).font(.caption).foregroundStyle(.secondary)
                }
                .padding(.horizontal, 8).padding(.vertical, 6)
                if m != memory.last { Divider() }
            }
        }
        let changes = view["memoryLog"].array
        if !changes.isEmpty {
            SectionTitle(title: L.text("最近的改动"))
            AssistantLog(store: store, entries: changes, empty: "")
        }
    }

    private func save(_ id: String) {
        Task { if await store.editAssistantMemory(id, text: text) { editing = nil } }
    }
}

/// Log entries: what was done and when, with 撤销 where it can be undone.
struct AssistantLog: View {
    let store: AppStore
    let entries: [JSON]
    let empty: String

    var body: some View {
        Card(padding: entries.isEmpty ? 14 : 6) {
            if entries.isEmpty { Text(empty).foregroundStyle(.secondary) }
            ForEach(entries, id: \.self) { e in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(e["line"].str).strikethrough(e["undone"].truthy).foregroundStyle(e["undone"].truthy ? .secondary : .primary)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 8)
                    Text(e["at"].str).font(.caption).foregroundStyle(.secondary)
                    if e["undone"].truthy {
                        Text(L.text("已撤销")).font(.caption).foregroundStyle(.secondary)
                    } else if e["canUndo"].truthy {
                        Button(L.text("撤销")) { Task { await store.undoAssistant(e["id"].str) } }.controlSize(.small)
                    }
                }
                .padding(.horizontal, 8).padding(.vertical, 5)
                if e != entries.last { Divider() }
            }
        }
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
                       detail: setup["consented"].string.map { L.text("\($0) 同意的；撤回后助理停下") } ?? L.text("还没同意，助理不收集也不干活")) {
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
