import AppKit
import SwiftUI

// The steward's context (上下文): what it reads, what it did with that, and the wiki it keeps
// from it, each source with its own settings (the notifications source with what it judged today
// and when it judges). Its name, model, privacy, how often it organizes and WeChat are in its
// settings sheet (`StewardSettingsSheet`).
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward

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

/// 信息源: the sources in the server's parts (this Mac, Apple's apps, accounts, services), each
/// headed by how often it is looked at and followed by what it can still add; above them how
/// many it reads, the add menu in the same parts and the button to read them all now.
struct StewardSources: View {
    let store: AppStore
    let view: JSON

    var body: some View {
        let sources = view["sources"].array
        let parts = view["setup"]["parts"].array
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(L.text("在读")).font(.display(.title3)).accessibilityAddTraits(.isHeader)
                Text(verbatim: "\(sources.count)").font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                Menu {
                    // The server says what goes where, and which there is one of and is there.
                    ForEach(parts, id: \.["title"].str) { part in
                        Section(part["title"].str) {
                            ForEach(part["items"].array, id: \.["name"].str) { item in
                                Button { add(item) } label: {
                                    Label {
                                        Text(item["name"].str) + Text(verbatim: "  ") + Text(item["sub"].str).foregroundStyle(.secondary)
                                    } icon: {
                                        Image(nsImage: SourceMark.image(kind: item["kind"].str, preset: item["preset"].str, size: 16))
                                    }
                                }
                                .disabled(item["added"].truthy)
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
            Text(L.text("只读；你允许的文件夹会帮你整理。写简报和整理 Wiki 前都会看一遍。"))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            // A card is its source, whatever its line says: collecting rewrites the line, and must not
            // build the card anew under the person's hand.
            ForEach(parts, id: \.["title"].str) { part in
                VStack(alignment: .leading, spacing: 8) {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text(part["title"].str).font(.subheadline.weight(.semibold)).accessibilityAddTraits(.isHeader)
                        Text(part["how"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    ForEach(part["sources"].array.compactMap { id in sources.first { $0["id"] == id } }, id: \.["id"].str) { s in
                        StewardSourceCard(store: store, source: s)
                    }
                    if let hint = part["hint"].string {
                        SourceHint(lead: hint, items: part["items"].array.filter { $0["suggest"].truthy }, add: add)
                    }
                }
                .padding(.top, 6)
            }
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

    /// Add what the menu's `item` names: a folder is picked first, an account or an Apple app is
    /// connected through its sheet, another account's folder goes on the sessions source there
    /// is, the rest are added as they are.
    private func add(_ item: JSON) {
        switch item["kind"].str {
        case "folder": addFolder()
        case "connector":
            if let p = view["setup"]["presets"].array.first(where: { $0["preset"].str == item["preset"].str }) {
                store.openConnect(p)
            }
        case "sessions" where item["source"].string != nil:
            if let s = view["sources"].array.first(where: { $0["id"] == item["source"] }), let path = pickSessionFolder(store) {
                Task { await store.addSessionFolder(s, path) }
            }
        default: Task { await store.addStewardSource(["kind": item["kind"]]) }
        }
    }
}

/// What a part of the sources page can still add, each a link: everything when it holds nothing.
struct SourceHint: View {
    let lead: String
    let items: [JSON]
    let add: (JSON) -> Void

    var body: some View {
        HStack(spacing: 8) {
            Text(lead).foregroundStyle(.secondary)
            ForEach(items, id: \.["name"].str) { item in
                Button { add(item) } label: {
                    HStack(spacing: 4) {
                        SourceMarkView(kind: item["kind"].str, preset: item["preset"].str, size: 14)
                        Text(item["name"].str.replacingOccurrences(of: "…", with: ""))
                    }
                }
                .buttonStyle(.link)
            }
            Spacer(minLength: 0)
        }
        .font(.callout)
        .padding(.horizontal, 12).padding(.vertical, 8)
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Color.secondary.opacity(0.3), style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
    }
}

/// Pick a folder of agent sessions: another account's or profile's, in hidden folders as often.
@MainActor
func pickSessionFolder(_ store: AppStore) -> String? {
    let p = NSOpenPanel()
    p.canChooseDirectories = true
    p.canChooseFiles = false
    // Profiles live in hidden folders (~/.claude-work, ~/.codex-2).
    p.showsHiddenFiles = true
    p.directoryURL = URL(fileURLWithPath: NSHomeDirectory())
    p.message = store.steward?["sessions"]["pick"].str ?? ""
    p.prompt = L.text("添加")
    return p.runModal() == .OK ? p.url?.path : nil
}

/// One source: its name, what it holds and its switch, always (the notifications source also with
/// what it judged today); what it reads (a folder's path and whether it may tidy it, a
/// sessions source's folders, the notification apps' tiers and proactive judging) under it once
/// opened (`AppStore.stewardPanels.sourcesOpen`). The notification apps are read as the
/// card shows, open or not, so its line and the tiers are current when it opens.
struct StewardSourceCard: View {
    let store: AppStore
    let source: JSON

    var body: some View {
        let id = source["id"].str
        let open = store.stewardPanels.sourcesOpen.contains(id)
        Card(tint: tint) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Button { withAnimation(Motion.quick) { toggle(id) } } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                            .rotationEffect(.degrees(open ? 90 : 0))
                        SourceMarkView(kind: source["kind"].str, preset: connector["preset"].str)
                            // Its body sits on the name's line, as an emoji would.
                            .alignmentGuide(.firstTextBaseline) { d in d.height * 0.8 }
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
                    if SourceKind.of(source) == .folder {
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
            if SourceKind.of(source) == .notifications, let seen = store.steward?["seen"], let line = seen["line"].string {
                Text(line).font(.callout).fixedSize(horizontal: false, vertical: true)
                if let f = seen["failure"].string {
                    Text(f).font(.callout).foregroundStyle(Tone.red.color).fixedSize(horizontal: false, vertical: true)
                }
            }
            if open {
                Divider()
                switch SourceKind.of(source) {
                case .folder:
                    Text(L.tilde(source["path"].str)).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
                    FolderTidy(store: store, source: source)
                case .sessions:
                    SessionFolders(store: store, source: source)
                case .connector:
                    ConnectorDetails(store: store, source: source)
                case .notifications:
                    NotificationApps(store: store, source: source)
                    Divider()
                    StewardProactive(store: store, setup: store.steward?["setup"] ?? .null, caption: store.steward?["seen"]["caption"].str ?? "")
                case nil:
                    // A kind from a newer service: its line above says what it is; nothing to set here.
                    EmptyView()
                }
            }
        }
        .task(id: id) { if SourceKind.of(source) == .notifications { await store.loadNotificationApps(id) } }
    }

    private func toggle(_ id: String) {
        if store.stewardPanels.sourcesOpen.contains(id) { store.stewardPanels.sourcesOpen.remove(id) } else { store.stewardPanels.sourcesOpen.insert(id) }
    }

    private var connector: JSON { source["connector"] }

    /// How the card stands out: a connector when its status says so, the others when they failed.
    private var tint: Color? {
        if !connector.isNull { return connector["status"]["alert"].truthy ? statusTone.color : nil }
        return source["error"].string == nil ? nil : Tone.red.color
    }

    /// A connector's status in the server's colour; another source is red when it failed.
    private var statusTone: Tone {
        Tone(rawValue: connector["status"]["tone"].str) ?? (source["error"].string == nil ? .gray : .red)
    }
}

/// What a sessions source reads, each to remove: Janus's own chats and team runs first (the
/// server's `janus` rows; one left out can be added back), then the folders, with a button to add
/// another: any agent's root, a second profile's (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`,
/// `PI_CODING_AGENT_DIR`) or the records themselves. The server works out whose it is and where
/// the records are; the words come from it.
// @project-doc docs/domains/20261206-steward_sources.md#sources
struct SessionFolders: View {
    let store: AppStore
    let source: JSON

    var body: some View {
        let records = source["records"].array
        let janus = source["janus"].array
        VStack(alignment: .leading, spacing: 2) {
            ForEach(janus.filter { $0["on"].truthy }, id: \.self) { j in
                HStack(spacing: 6) {
                    // Not a folder: marked as Janus's own database, with what of it is read.
                    Text(j["label"].str).font(.caption).foregroundStyle(.secondary)
                    Text(j["tag"].str).font(.caption2).chip(.accentColor)
                        .help(L.tilde(j["path"].str))
                    Text(j["reads"].str).font(.caption).foregroundStyle(.tertiary).lineLimit(1)
                    Spacer(minLength: 4)
                    IconButton(symbol: "minus.circle", label: L.text("不再读这些会话"), size: 10, color: .secondary,
                               help: L.text("不再读这些会话，从它们收进来的内容一起删掉")) {
                        Task { await saveJanus(janus.filter { $0["on"].truthy && $0 != j }) }
                    }
                }
                .padding(.horizontal, 4)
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
                .padding(.horizontal, 4).padding(.vertical, 1)
                // A folder just added shows where it went.
                .background(store.stewardPanels.freshFolders.contains(r["path"].str) ? Color.accentColor.opacity(0.15) : .clear)
            }
            HStack {
                Text(L.text("多个账号或 profile 时，把它们的目录也加进来")).font(.caption).foregroundStyle(.secondary)
                Spacer()
                ForEach(janus.filter { !$0["on"].truthy }, id: \.self) { j in
                    Button(L.text("加回「\(j["label"].str)」")) { Task { await saveJanus(janus.filter { $0["on"].truthy || $0 == j }) } }
                }
                Button(L.text("添加目录…")) {
                    if let path = pickSessionFolder(store) { Task { await store.addSessionFolder(source, path) } }
                }
                    .help(pick)
            }
            .padding(.top, 4)
        }
    }

    private var pick: String { store.steward?["sessions"]["pick"].str ?? "" }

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
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward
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
