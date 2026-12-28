import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// 信息源: what the steward reads, in the server's parts (this Mac, Apple's apps, accounts,
/// services), each headed by how often it is looked at; a way to read them all now, and to add one.
struct StewardSources: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON
    @Local private var adding = false

    var body: some View {
        let sources = view["sources"].array
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(L.text("它只读，不改这些地方的内容；你允许的文件夹，它会提方案帮你收拾。")).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if !sources.isEmpty {
                Button(view["look"]["label"].str) { Task { await steward.collectSteward() } }
                    .buttonStyle(.line).controlSize(.small)
                    .disabled(view["look"]["busy"].truthy)
                    .help(L.text("马上从每个信息源收一遍新内容。账号和「也收」的 MCP 服务器会调用模型，要等一会儿。"))
            }
        }
        ForEach(view["setup"]["parts"].array.filter { !$0["sources"].array.isEmpty }, id: \.["title"].str) { part in
            VStack(alignment: .leading, spacing: 0) {
                BlockTitle(part["title"].str)
                Text(part["how"].str).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true).padding(.bottom, 6)
                // A row is its source, whatever its line says: collecting rewrites the line, and must
                // not build the row anew under the person's hand.
                ForEach(part["sources"].array.compactMap { id in sources.first { $0["id"] == id } }, id: \.["id"].str) {
                    SourceRow(store: store, steward: steward, source: $0)
                }
            }
            .padding(.top, 20)
        }
        Button { adding = true } label: { Label(L.text("加一个信息源"), systemImage: "plus") }
            .buttonStyle(sources.isEmpty ? FilledButtonStyle.primary : .line)
            .padding(.top, 16)
            .picker(isPresented: $adding, width: 320) { addable }
    }

    /// What can be added, in the same parts; what there is one of, and is there, is greyed.
    private var addable: some View {
        ForEach(view["setup"]["parts"].array, id: \.["title"].str) { part in
            PickSection(part["title"].str)
            ForEach(part["items"].array, id: \.["name"].str) { item in
                PickRow(title: item["name"].str, detail: item["sub"].str, on: item["added"].truthy) {
                    adding = false
                    add(item)
                } lead: {
                    SourceMark(kind: item["kind"].str, preset: item["preset"].str, size: 18).foregroundStyle(Color.dim)
                }
                .disabled(item["added"].truthy)
            }
        }
    }

    /// Add `item`: a folder is picked first, an account or an Apple app is connected through its
    /// sheet, another account's folder goes on the sessions source there is, the rest are added as
    /// they are.
    private func add(_ item: JSON) {
        switch SourceKind.of(item) {
        case .folder:
            guard let url = chooseFolder(prompt: L.text("加为信息源")) else { return }
            Task { await steward.addStewardSource(["kind": "folder", "path": JSON(url.path)]) }
        case .connector:
            if let p = view["setup"]["presets"].array.first(where: { $0["preset"].str == item["preset"].str }) { steward.openConnect(p) }
        case .sessions where item["source"].string != nil:
            if let s = view["sources"].array.first(where: { $0["id"] == item["source"] }), let path = pickSessionFolder(steward) {
                Task { await steward.addSessionFolder(s, path) }
            }
        case .sessions, .notifications, nil: Task { await steward.addStewardSource(["kind": item["kind"]]) }
        }
    }
}

/// Pick a folder of agent sessions: another account's or profile's, in hidden folders as often
/// (~/.claude-work, ~/.codex-2).
@MainActor
private func pickSessionFolder(_ steward: StewardStore) -> String? {
    chooseFolder(prompt: L.text("添加"), message: steward.view?["sessions"]["pick"].str ?? "", start: NSHomeDirectory(), hidden: true)?.path
}

/// One source: its name, what came in (or why it can't be read, with the way out), its switch, and
/// under them what is set most: the apps whose notifications are read, how often an account is, a
/// folder's tidying. The rest opens under the row.
private struct SourceRow: View {
    let store: AppStore
    let steward: StewardStore
    let source: JSON
    @Environment(\.openURL) private var openURL

    private var id: String { source["id"].str }
    private var connector: JSON { source["connector"] }
    private var open: Bool { steward.stewardPanels.sourcesOpen.contains(id) }
    private var kind: SourceKind? { SourceKind.of(source) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: 12) {
                SourceMark(kind: source["kind"].str, preset: connector["preset"].str, size: 18).foregroundStyle(Color.faint).padding(.top, 1)
                words.frame(maxWidth: .infinity, alignment: .leading)
                Toggle(L.text("读「\(source["name"].str)」"), isOn: Binding(get: { source["enabled"].truthy }, set: { on in
                    Task { await steward.updateStewardSource(id, ["enabled": JSON(on)]) }
                }))
                menu
            }
            if open {
                Group {
                    switch kind {
                    case .sessions:
                        VStack(alignment: .leading, spacing: 20) {
                            SessionFolders(steward: steward, source: source)
                            KeptSessions(steward: steward, kept: source["sessions"])
                        }
                    case .connector: ConnectorDetails(steward: steward, source: source)
                    default: EmptyView()
                    }
                }
                .padding(.leading, 30).padding(.top, 12)
            }
        }
        .padding(.horizontal, 8).padding(.vertical, 10)
        .overlay(alignment: .top) { Color.line.frame(height: 1) }
        .task(id: id) { if kind == .notifications { await steward.loadNotificationApps(id) } }
    }

    @ViewBuilder private var words: some View {
        let alert = connector["status"]["alert"].truthy
        VStack(alignment: .leading, spacing: 5) {
            VStack(alignment: .leading, spacing: 1) {
                Text(source["name"].str).lineLimit(1).truncationMode(.middle)
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(source["line"].str).foregroundStyle(alert ? Color.you : .faint).fixedSize(horizontal: false, vertical: true)
                    if source["enabled"].truthy { ConnectorStatusAction(steward: steward, source: source) }
                }
                .font(.note)
            }
            if let p = Problem(connector["status"]["problem"]) ?? Problem(source["problem"]) {
                ProblemNote(problem: p, store: store, here: .stewardSources)
            }
            if source["enabled"].truthy {
                if kind == .notifications { NotificationApps(store: store, steward: steward, source: source) }
                FlowLayout(spacing: 6) {
                    if !connector["every"].isNull {
                        let e = connector["every"]
                        Choice(label: e["label"].str, choices: e["choices"].array.map { ($0["every"].str, $0["label"].str) }, picked: e["every"].str) { every in
                            Task { await steward.updateStewardSource(id, ["every": JSON(every)]) }
                        }
                        .help(e["note"].str)
                    }
                    if !source["tidy"].isNull { tidy(source["tidy"]) }
                    if kind == .sessions || kind == .connector {
                        Button {
                            withAnimation(Motion.quick) { if open { steward.stewardPanels.sourcesOpen.remove(id) } else { steward.stewardPanels.sourcesOpen.insert(id) } }
                        } label: {
                            HStack(spacing: 6) {
                                Text(kind == .sessions ? L.text("读哪些目录，存了什么") : L.text("想收什么，收了什么"))
                                DisclosureChevron(open: open)
                            }
                        }
                        .buttonStyle(.option)
                        .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                    }
                }
                .padding(.leading, -8)
            }
        }
    }

    /// A folder's tidying: how often the steward looks at it to propose a plan (never at first), and
    /// a way to look now or to the plan that waits.
    @ViewBuilder private func tidy(_ t: JSON) -> some View {
        let every = t["every"].str
        Text(L.text("让管家收拾")).font(.note).foregroundStyle(Color.dim).padding(.leading, 8).frame(minHeight: 28)
        Choice(label: L.text("让管家收拾"), choices: t["choices"].array.map { ($0["every"].str, $0["label"].str) }, picked: every) { every in
            Task { await steward.updateStewardSource(id, ["tidy": JSON(every)]) }
        }
        .help(t["note"].str)
        if let plan = steward.view?["today"]["tidyPlans"].array.first(where: { $0["sourceId"].str == id }) {
            Button(L.text("看收拾方案")) {
                steward.stewardPanels.plansOpen.insert(plan["id"].str)
                store.stewardTab = .today
            }
            .buttonStyle(.option)
        } else if TidyEvery(rawValue: every) != .off {
            Button(t["busy"].truthy ? t["line"].str : L.text("现在收拾")) { Task { await steward.tidyStewardNow(id) } }
                .buttonStyle(.option)
                .disabled(t["busy"].truthy)
                .help(t["line"].str)
        }
    }

    private var menu: some View {
        MoreMenu {
            if !connector.isNull {
                Button(L.text("重新登录…")) { Task { await steward.connectAgain(source, at: "login") } }
            }
            if kind == .folder {
                Button(L.text("在 Finder 中显示")) { openURL(URL(fileURLWithPath: source["path"].str)) }
            }
            Button(L.text("移除…")) { Task { await steward.removeStewardSource(source) } }
        }
    }
}

/// What a sessions source reads, each to leave out: Janus's own chats and tasks first (the
/// server's `janus` rows; one left out can be added back), then the folders, with a button to add
/// another: any agent's root, a second profile's (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`,
/// `PI_CODING_AGENT_DIR`) or the records themselves. The server works out whose it is and where
/// the records are.
private struct SessionFolders: View {
    let steward: StewardStore
    let source: JSON

    var body: some View {
        let records = source["records"].array, janus = source["janus"].array
        VStack(alignment: .leading, spacing: 8) {
            ForEach(janus.filter { $0["on"].truthy }, id: \.self) { j in
                row(j["label"].str, j["reads"].str) { await saveJanus(janus.filter { $0["on"].truthy && $0 != j }) }
                    .help(L.tilde(j["path"].str))
            }
            ForEach(records, id: \.self) { r in
                let fresh = steward.stewardPanels.freshFolders[r["path"].str] != nil
                row(r["agent"].str, L.tilde(r["path"].str), lit: fresh) { await save(records.filter { $0 != r }) }
                    // A folder just added shows where it went.
                    .background(fresh ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
            }
            FlowLayout(spacing: 6) {
                Button(L.text("加一个目录…")) {
                    if let path = pickSessionFolder(steward) { Task { await steward.addSessionFolder(source, path) } }
                }
                .help(L.text("多个账号或 profile 时，把它们的目录也加进来"))
                ForEach(janus.filter { !$0["on"].truthy }, id: \.self) { j in
                    Button(L.text("加回「\(j["label"].str)」")) { Task { await saveJanus(janus.filter { $0["on"].truthy || $0 == j }) } }
                }
            }
            .buttonStyle(.line).controlSize(.small)
        }
    }

    private func row(_ name: String, _ detail: String, lit: Bool = false, leave: @escaping () async -> Void) -> some View {
        HStack(spacing: 10) {
            TwoLines(name, detail, lit: lit)
            Spacer(minLength: 6)
            AsyncButton(L.text("不再读")) { await leave() }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.faint(on: lit))
                .help(L.text("从它收进来的内容一起删掉"))
        }
    }

    private func saveJanus(_ on: [JSON]) async {
        await steward.updateStewardSource(source["id"].str, ["janus": JSON.array(on.map { $0["of"] })])
    }

    private func save(_ records: [JSON]) async {
        await steward.updateStewardSource(source["id"].str, ["records": JSON.array(records.map { ["of": $0["of"], "path": $0["path"]] })])
    }
}

/// The apps Notification Center has notifications of, each to tick for collecting, saved at once;
/// what collecting means, in the server's words, on the first line. When they can't be read, why,
/// and the way to the permission.
private struct NotificationApps: View {
    let store: AppStore
    let steward: StewardStore
    let source: JSON
    @Local private var all = false
    private static let shown = 8

    var body: some View {
        let id = source["id"].str
        let read = steward.notificationApps[id]
        let collected = Set(source["apps"].array.map(\.str))
        if let problem = read.flatMap({ Problem($0["problem"]) }) {
            ProblemNote(problem: problem, store: store, here: .stewardSources) { await steward.loadNotificationApps(id) }
        } else if let apps = read?["apps"].array {
            VStack(alignment: .leading, spacing: 6) {
                ForEach([read?["note"].str ?? "", read?["line"].str ?? ""].filter { !$0.isEmpty }, id: \.self) {
                    Text($0).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
                }
                FlowLayout(spacing: 12, lines: 6) {
                    ForEach(all ? apps : Array(apps.prefix(Self.shown)), id: \.["app"].str) { a in
                        let app = a["app"].str, on = collected.contains(app)
                        HStack(spacing: 6) {
                            CheckBox(on: on, label: app) { Task { await steward.collectNotificationApp(source, app, !on) } }
                            Text(app)
                        }
                        .help(L.text("通知中心里有 \(a["count"].int ?? 0) 条"))
                    }
                    if apps.count > Self.shown {
                        Button(all ? L.text("收起") : L.text("全部 \(apps.count) 个")) { all.toggle() }.buttonStyle(.textLink).foregroundStyle(Color.faint)
                    }
                }
            }
            .font(.note)
        } else {
            ProgressView().controlSize(.mini)
        }
    }
}
