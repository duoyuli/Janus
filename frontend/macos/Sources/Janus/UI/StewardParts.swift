import AppKit
import SwiftUI

// The steward's context (上下文): what it reads, what it did with that, and the wiki it keeps
// from it, each source with its own settings (the notifications source with what it judged today
// and when it judges). Its name, model, privacy, how often it organizes and WeChat are in its
// settings sheet (`StewardSettingsSheet`).
// @project-doc docs/architecture/20261031-frontend.md#steward

/// 上下文: three cards in the order things flow (the sources, the operations log, the wiki that
/// settles out of them), each with the server's line (`context`), and the chosen one's part under
/// them.
struct StewardContextPage: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        PageHeader(title: L.text("上下文"), subtitle: L.text("它读哪些地方、做了什么、沉淀下什么"))
        HStack(spacing: 8) {
            ForEach(StewardContext.allCases) { part in
                if part != StewardContext.allCases.first {
                    Image(systemName: "arrow.right").font(.caption).foregroundStyle(.tertiary).accessibilityHidden(true)
                }
                StewardContextStep(part: part, line: view["context"][part.rawValue].str, chosen: store.stewardContext == part) {
                    withAnimation(Motion.quick) { store.stewardContext = part }
                }
            }
        }
        switch store.stewardContext {
        case .sources: StewardSources(store: store, view: view)
        case .wiki: StewardWiki(store: store, view: view)
        case .log: StewardLog(store: store, view: view)
        }
    }
}

/// One card of the context page: its part, the server's line about it, and whether it is shown.
struct StewardContextStep: View {
    let part: StewardContext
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
struct StewardContextLead<Actions: View>: View {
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
struct StewardSources: View {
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
                    Button(view["sessions"]["add"].str) { Task { await store.addStewardSource(["kind": "sessions"]) } }
                        .disabled(sources.contains { $0["kind"].str == "sessions" })
                    Button(L.text("系统通知")) { Task { await store.addStewardSource(["kind": "notifications"]) } }
                        .disabled(sources.contains { $0["kind"].str == "notifications" })
                    // Calendar, Reminders and Notes are on this Mac too; the accounts are connected.
                    ForEach(view["setup"]["presets"].array.filter { $0["local"].truthy }, id: \.["preset"].str) { p in
                        Button { store.openConnect(p) } label: {
                            Text(p["name"].str) + Text(verbatim: "  ") + Text(p["sub"].str).foregroundStyle(.secondary)
                        }
                    }
                    Section(L.text("连接")) {
                        ForEach(view["setup"]["presets"].array.filter { !$0["local"].truthy }, id: \.["preset"].str) { p in
                            Button { store.openConnect(p) } label: {
                                Text(p["name"].str) + Text(verbatim: "  ") + Text(p["sub"].str).foregroundStyle(.secondary)
                            }
                        }
                    }
                } label: {
                    Label(L.text("添加"), systemImage: "plus")
                }
                .fixedSize()
                Button(L.text("现在看一遍")) { Task { await store.collectSteward() } }
                    .disabled(sources.isEmpty)
                    .help(L.text("马上从各个信息源收一遍新内容；平时系统通知每分钟、其他每 15 分钟自动收一次"))
                Spacer(minLength: 0)
            }
            Text(L.text("都只读，系统通知每分钟看一遍，连接的账号、日历、提醒事项和备忘录每 5 到 15 分钟，其他每 15 分钟看一遍，写简报和整理前也看一遍。会话只取你自己说的话；系统通知要给 Janus 完整磁盘访问，只读你选了档的应用；日历、提醒事项和备忘录由 macOS 先问你允不允许。"))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if sources.isEmpty {
                EmptyNote(L.text("还没有信息源。从「添加」加一个。"))
            }
            // A card is its source, whatever its line says: collecting rewrites the line, and must not
            // build the card anew under the person's hand.
            ForEach(sources, id: \.["id"].str) { s in StewardSourceCard(store: store, source: s) }
        }
    }

    private func addFolder() {
        let p = NSOpenPanel()
        p.canChooseDirectories = true
        p.canChooseFiles = false
        p.prompt = L.text("加为信息源")
        guard p.runModal() == .OK, let url = p.url else { return }
        Task { await store.addStewardSource(["kind": "folder", "path": JSON(url.path)]) }
    }
}

/// One source: its name, what it holds and its switch, always (the notifications source also with
/// what it judged today); what it reads (a folder's path and whether it may propose changes, a
/// sessions source's folders, the notification apps' tiers and proactive judging) under it once
/// opened (`AppStore.stewardSourcesOpen`). The notification apps are read as the
/// card shows, open or not, so its line and the tiers are current when it opens.
struct StewardSourceCard: View {
    let store: AppStore
    let source: JSON

    var body: some View {
        let id = source["id"].str
        let open = store.stewardSourcesOpen.contains(id)
        Card(tint: tint) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Button { withAnimation(Motion.quick) { toggle(id) } } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                            .rotationEffect(.degrees(open ? 90 : 0))
                        if connector.isNull {
                            Image(systemName: icon).foregroundStyle(.secondary).accessibilityHidden(true)
                        } else {
                            ConnectorIcon(preset: connector["preset"].str)
                        }
                        Text(source["name"].str).font(.headline).lineLimit(1).truncationMode(.middle)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(open ? L.text("收起它的设置") : L.text("展开它的设置：读什么、读多少"))
                .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                Spacer(minLength: 4)
                Toggle(L.text("读这个信息源"), isOn: Binding(get: { source["enabled"].truthy }, set: { on in
                    Task { await store.updateStewardSource(id, ["enabled": JSON(on)]) }
                }))
                .toggleStyle(.switch).labelsHidden().controlSize(.small)
                MoreMenu {
                    if !connector.isNull {
                        Button(L.text("改读什么…")) { Task { await store.connectAgain(source, at: "reads") } }
                        Button(L.text("重新登录…")) { Task { await store.connectAgain(source, at: "login") } }
                    }
                    if source["kind"].str == "folder" {
                        Button(L.text("在 Finder 中显示")) { NSWorkspace.shared.open(URL(fileURLWithPath: source["path"].str)) }
                    }
                    Divider()
                    Button(L.text("移除…"), role: .destructive) { Task { await store.removeStewardSource(source) } }
                }
            }
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if let label = connector["status"]["label"].string { Pill(label, statusTone) }
                Text(source["line"].str).font(.callout).foregroundStyle(source["error"].string == nil ? Color.secondary : statusTone.color)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                if !connector.isNull { ConnectorStatusAction(store: store, source: source) }
            }
            if !open, let today = connector["today"]["line"].string {
                Text(L.text("今天：\(today)")).font(.caption).foregroundStyle(.secondary)
            }
            if source["kind"].str == "notifications", let seen = store.steward?["seen"], let line = seen["line"].string {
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
                case "sessions":
                    SessionFolders(store: store, source: source)
                case "connector":
                    ConnectorDetails(store: store, source: source)
                default:
                    NotificationApps(store: store, source: source)
                    Divider()
                    StewardProactive(store: store, setup: store.steward?["setup"] ?? .null, caption: store.steward?["seen"]["caption"].str ?? "")
                }
            }
        }
        .task(id: id) { if source["kind"].str == "notifications" { await store.loadNotificationApps(id) } }
    }

    private func toggle(_ id: String) {
        if store.stewardSourcesOpen.contains(id) { store.stewardSourcesOpen.remove(id) } else { store.stewardSourcesOpen.insert(id) }
    }

    private var connector: JSON { source["connector"] }

    /// How the card stands out: a connector by its status, the others when they failed.
    private var tint: Color? {
        if !connector.isNull { return ["login", "down", "limited", "newTools"].contains(connector["status"]["kind"].str) ? statusTone.color : nil }
        return source["error"].string == nil ? nil : Tone.red.color
    }

    private var statusTone: Tone {
        switch connector["status"]["kind"].str {
        case "ok", "lookup": .green
        case "first": .blue
        case "login", "down": .red
        case "limited", "newTools": .amber
        case "off": .gray
        default: source["error"].string == nil ? .gray : .red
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
// @project-doc docs/domains/20261202-steward.md#sources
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

    private var pick: String { store.steward?["sessions"]["pick"].str ?? "" }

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
        await store.updateStewardSource(source["id"].str, ["janus": JSON.array(on.map { $0["of"] })])
    }

    private func save(_ records: [JSON]) async {
        await store.updateStewardSource(source["id"].str, ["records": JSON.array(records.map { ["of": $0["of"], "path": $0["path"]] })])
    }
}

/// The apps Notification Center has notifications of, right on the notifications card, each in a
/// tier picked from a menu (off, collect, judge) and saved at once;
/// above them what each tier does and what judging sends where, in the server's words. Read when
/// its card shows (`StewardSourceCard`); when they can't be read, why, and the way to the permission.
// @project-doc docs/architecture/20261031-frontend.md#steward
struct NotificationApps: View {
    let store: AppStore
    let source: JSON
    @Local private var all = false
    private static let shown = 8

    var body: some View {
        let id = source["id"].str
        let read = store.notificationApps[id]
        let tierOf = Dictionary(source["apps"].array.map { ($0["app"].str, $0["tier"].str) }, uniquingKeysWith: { a, _ in a })
        let tiers = store.steward?["setup"]["tiers"].array ?? []
        VStack(alignment: .leading, spacing: 4) {
            if let error = read?["error"].string {
                Text(error).font(.callout).foregroundStyle(Tone.red.color).fixedSize(horizontal: false, vertical: true)
                HStack {
                    Button(L.text("打开权限设置")) { store.openSettings(.permissions) }
                    Button(L.text("再读一次")) { Task { await store.loadNotificationApps(id) } }
                }
            } else if let apps = read?["apps"].array {
                Text(store.steward?["setup"]["tierNote"].str ?? "")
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

/// What the person calls the steward: the sidebar and its pages say it, and so does it. Empty
/// means the default, which the field shows greyed (`shown`).
struct StewardNameRow: View {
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
        Task { await store.setStewardName(draft) }
    }
}
