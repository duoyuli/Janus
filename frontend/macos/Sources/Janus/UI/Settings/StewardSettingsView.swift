import SwiftUI

/// Settings › 管家: what is set about the steward as a whole, apart from any one of its pages: its
/// name and model, WeChat, and privacy. What belongs to a page is set on it: the daily brief's time
/// on the briefs page, how often it organizes on the wiki, proactive reminders on the notifications
/// source, which teams it may pass work to on the teams page. Every line and choice is the server's
/// view (`GET /api/steward`); each part saves on its own.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward
struct StewardSettingsView: View {
    let store: AppStore

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                if let view = store.steward {
                    content(view)
                } else {
                    ProgressView().frame(maxWidth: .infinity).padding(40)
                }
            }
            .scrollsOnce(proxy, to: Binding(get: { store.settingsSection }, set: { store.settingsSection = $0 }))
        }
        .task { await store.loadSteward() }
    }

    private func content(_ view: JSON) -> some View {
        let setup = view["setup"]
        return VStack(alignment: .leading, spacing: 16) {
            Card { StewardNameRow(store: store, name: setup["name"].str, shown: view["name"].str) }
            SectionTitle(title: L.text("模型"))
            Card { StewardModelForm(store: store, setup: setup) }
            SectionTitle(title: L.text("微信")).id(SettingsSection.weixin)
            StewardWeixin(store: store, w: view["weixin"])
            SectionTitle(title: L.text("隐私")).id(SettingsSection.privacy)
            Card { StewardMe(store: store, privacy: setup["privacy"]) }
            Card { StewardNeverRead(store: store, privacy: setup["privacy"]) }
            Card { StewardPrivacy(store: store, setup: setup) }
        }
        .frame(maxWidth: 760, alignment: .leading)
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }
}

/// Who the steward knows the person to be: what their connected accounts say (marked, removed
/// with the account), and the names and addresses they added, each to remove; a field adds one.
// @project-doc docs/domains/20261206-steward_sources.md#privacy
struct StewardMe: View {
    let store: AppStore
    let privacy: JSON
    @Local private var draft = ""

    var body: some View {
        let me = privacy["me"].array
        let mine = me.filter { !$0["auto"].truthy }.map { $0["text"] }
        VStack(alignment: .leading, spacing: 8) {
            Text(L.text("管家认得的你")).font(.headline)
            Text(L.text("这些都是你：管家靠它们分清你发出的、你答应的和别人对你说的。连接的账号自动加上；工作邮箱、常用的称呼可以自己加。"))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            ForEach(me, id: \.self) { m in
                HStack(spacing: 8) {
                    Text(m["text"].str).font(.callout).textSelection(.enabled)
                    Text(m["from"].str).font(.caption).foregroundStyle(.secondary)
                    Spacer(minLength: 8)
                    if m["auto"].truthy {
                        Pill(L.text("自动"))
                    } else {
                        IconButton(symbol: "minus.circle", label: L.text("删掉"), size: 11, color: .secondary, help: L.text("删掉")) {
                            Task { await store.saveStewardPrivacy(["me": .array(mine.filter { $0 != m["text"] })]) }
                        }
                    }
                }
            }
            HStack {
                TextField(L.text("加一个邮箱或名字"), text: $draft).textFieldStyle(.roundedBorder).onSubmit(add)
                Button(L.text("添加"), action: add).disabled(draft.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
    }

    private func add() {
        let mine = privacy["me"].array.filter { !$0["auto"].truthy }.map { $0["text"] }
        let text = draft
        Task { if await store.saveStewardPrivacy(["me": .array(mine + [JSON(text)])]) { draft = "" } }
    }
}

/// What is never read, from any connected account: the built-in rules to turn off, the person's
/// own (a sender, a domain, a word) to remove or add; how many it stopped today.
// @project-doc docs/domains/20261206-steward_sources.md#privacy
struct StewardNeverRead: View {
    let store: AppStore
    let privacy: JSON
    @Local private var kind = "sender"
    @Local private var draft = ""

    var body: some View {
        let builtin = privacy["builtin"].array
        let never = privacy["never"].array
        VStack(alignment: .leading, spacing: 8) {
            Text(L.text("永远不读")).font(.headline)
            Text(L.text("对所有连接的账号生效：挡住的不收、不发给模型，只在卡片的「跳过的」里留标题。从下一次收集起生效。"))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if let stopped = privacy["stopped"].string {
                Text(stopped).font(.caption).foregroundStyle(.secondary)
            }
            ForEach(builtin, id: \.["builtin"].str) { b in
                Toggle(isOn: Binding(get: { b["on"].truthy }, set: { on in
                    let off = builtin.filter { $0["builtin"] == b["builtin"] ? !on : !$0["on"].truthy }.map { $0["builtin"] }
                    Task { await store.saveStewardPrivacy(["neverOff": .array(off)]) }
                })) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(b["label"].str)
                        Text(b["sub"].str).font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
            if !never.isEmpty { Divider() }
            ForEach(never, id: \.self) { r in
                HStack(spacing: 8) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(r["line"].str).font(.callout)
                        Text(r["sub"].str).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 8)
                    IconButton(symbol: "minus.circle", label: L.text("删掉这条规则"), size: 11, color: .secondary, help: L.text("删掉这条规则")) {
                        Task { await store.saveStewardPrivacy(["never": .array(rules(never.filter { $0 != r }))]) }
                    }
                }
            }
            HStack {
                Picker("", selection: $kind) {
                    ForEach(privacy["kinds"].array, id: \.["kind"].str) { k in Text(k["label"].str).tag(k["kind"].str) }
                }
                .labelsHidden().fixedSize()
                TextField(L.text("加一个发件人、域名或关键词"), text: $draft).textFieldStyle(.roundedBorder).onSubmit(add)
                Button(L.text("添加"), action: add).disabled(draft.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
    }

    private func rules(_ rows: [JSON]) -> [JSON] {
        rows.map { ["kind": $0["kind"], "text": $0["text"]] }
    }

    private func add() {
        let all = rules(privacy["never"].array) + [["kind": JSON(kind), "text": JSON(draft)]]
        Task { if await store.saveStewardPrivacy(["never": .array(all)]) { draft = "" } }
    }
}

/// Consent to read and send to the model, taken back here; and deleting everything it has.
struct StewardPrivacy: View {
    let store: AppStore
    let setup: JSON

    var body: some View {
        SettingRow(title: L.text("同意读取并发给模型"),
                   detail: setup["consented"].string.map { L.text("\($0) 同意的；撤回后管家停下。") + setup["withdrawNote"].str } ?? L.text("还没同意，管家不收集也不干活"),
                   font: .body) {
            if setup["consented"].string != nil {
                Button(L.text("撤回")) { Task { await store.stewardConsent(false) } }
            } else {
                Button(L.text("同意")) { Task { await store.stewardConsent(true) } }
            }
        }
        Divider()
        SettingRow(title: L.text("删除管家的全部数据"), detail: L.text("设置、密钥、信息源、收进来的内容、Wiki、跟进、对话和日志"), font: .body) {
            Button(L.text("全部删除…"), role: .destructive) { Task { await store.forgetSteward() } }
        }
    }
}

extension View {
    /// Scrolls to the section a pane was opened at, once it shows or the section changes, then
    /// clears it so the person scrolls freely after.
    func scrollsOnce<S: Hashable>(_ proxy: ScrollViewProxy, to section: Binding<S?>) -> some View {
        let go = {
            guard let s = section.wrappedValue else { return }
            section.wrappedValue = nil
            // On first appearance the sections are laid out after this call; scroll on the next turn.
            DispatchQueue.main.async { withAnimation { proxy.scrollTo(s, anchor: .top) } }
        }
        return onAppear(perform: go).onChange(of: section.wrappedValue) { go() }
    }
}
