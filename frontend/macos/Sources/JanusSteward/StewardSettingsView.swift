import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// Settings › 管家: what is set about the steward as a whole: its name, its model and how hard it
/// thinks, WeChat, what it may use, how the wiki is kept, and privacy. What belongs to one thing is
/// set where that is: when the brief is written on the briefs, what a source reads on the source,
/// which projects it may start work in on the page and on the project. Every line and choice is the
/// server's view (`GET /api/steward`); each part saves on its own.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_settings
package struct StewardSettingsView: View {
    let store: AppStore
    let steward: StewardStore

    package init(store: AppStore, steward: StewardStore) {
        self.store = store
        self.steward = steward
    }

    package var body: some View {
        ScrollViewReader { proxy in
            VStack(spacing: 6) {
                Bar { Text(L.text("管家")).font(.strong).accessibilityAddTraits(.isHeader) } trail: {}
                ScrollPage(width: 720) {
                    LoadableView(state: steward.read, style: .note, store: store, retry: { await steward.loadSteward() }) { content($0) }
                }
            }
            .scrollsOnce(proxy, to: Binding(get: { store.settingsSection }, set: { store.settingsSection = $0 }))
        }
        .task { await steward.loadSteward() }
    }

    @ViewBuilder private func content(_ view: JSON) -> some View {
        let setup = view["setup"], status = view["wiki"]["status"]
        StewardNameLine(steward: steward, name: setup["name"].str, shown: view["name"].str)
        part(L.text("模型"), note: L.text("它读到的内容会发给这个接口。它不用你的 Claude 或 Codex 账号。")) {
            StewardModelForm(steward: steward, setup: setup)
            thinking(setup)
        }
        part(L.text("微信")) { StewardWechat(store: store, steward: steward, w: view["wechat"]) }.id(SettingsSection.wechat)
        part(L.text("它能用什么")) {
            // @project-doc docs/domains/20261202-steward.md#library
            toggle("library", setup["library"]).id(SettingsSection.stewardLibrary)
            // @project-doc docs/domains/20261202-steward.md#shell
            toggle("shell", setup["shell"]).id(SettingsSection.stewardShell)
            toggle("otherRuns", view["projects"]["otherRuns"])
        }
        part("Wiki") {
            if !status.isNull {
                SettingLine(title: L.text("多久归纳一次"), detail: status["note"].str) {
                    Choice(label: L.text("多久归纳一次"), choices: setup["organizeChoices"].array.map { (String($0["minutes"].int ?? 0), $0["label"].str) },
                           picked: String(setup["organizeMinutes"].int ?? 0), look: .field) { m in
                        Task { await steward.setStewardOrganize(minutes: Int(m) ?? 0) }
                    }
                }
                SettingLine(title: L.text("几点回看"), detail: status["revisitNote"].str) {
                    Choice(label: L.text("几点回看"), choices: setup["revisitChoices"].array.map { ($0["at"].str, $0["label"].str) },
                           picked: setup["revisitAt"].str, look: .field) { at in
                        Task { await steward.setStewardRevisit(at: at) }
                    }
                }
            }
            if !view["wiki"]["remote"].isNull { StewardWikiRemote(store: store, steward: steward, remote: view["wiki"]["remote"]) }
        }
        .id(SettingsSection.stewardWiki)
        part(L.text("隐私")) {
            toggle("aboutYou", setup["aboutYou"], line: setup["aboutYou"]["line"].str)
            StewardMe(steward: steward, privacy: setup["privacy"])
            SettingLine(title: L.text("读取并发给模型"), detail: setup["consented"].string.map { L.text("\($0) 同意的；撤回后管家停下。") + setup["withdrawNote"].str }
                ?? L.text("还没同意，管家不收集也不干活。")) {
                let agreed = setup["consented"].string != nil
                AsyncButton(agreed ? L.text("撤回") : L.text("同意")) { await steward.stewardConsent(!agreed) }
                    .buttonStyle(.line).controlSize(.small)
            }
            SettingLine(title: L.text("全部删除"), detail: L.text("模型设置、密钥、信息源、收进来的内容、Wiki、跟进、对话和操作记录都删掉，找不回来。")) {
                AsyncButton(L.text("全部删除…")) { await steward.forgetSteward() }
                    .buttonStyle(.line).controlSize(.small).foregroundStyle(Color.del)
            }
        }
        .id(SettingsSection.privacy)
    }

    private func part<Rows: View>(_ title: String, note: String = "", @ViewBuilder rows: () -> Rows) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            BlockTitle(title).padding(.horizontal, 8)
            if !note.isEmpty {
                Text(note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true).padding(.horizontal, 8).padding(.top, 2)
            }
            rows()
        }
        .padding(.top, 28)
    }

    /// One of the steward's switches, saved as it is switched (`key` in its settings); the title and
    /// what it means are the server's.
    private func toggle(_ key: String, _ setting: JSON, line: String = "") -> some View {
        SettingLine(title: setting["label"].str, detail: [setting["note"].str, line].filter { !$0.isEmpty }.joined(separator: "\n")) {
            Toggle(setting["label"].str, isOn: Binding(get: { setting["on"].truthy }, set: { on in
                Task { await steward.setStewardSwitch(key, on) }
            }))
        }
    }

    /// How hard the model thinks before it answers, saved as it is picked: the levels the model takes
    /// are the server's. While they are not known, or the model cannot think, the note says so and
    /// there is nothing to pick.
    // @project-doc docs/domains/20261202-steward.md#thinking
    private func thinking(_ setup: JSON) -> some View {
        SettingLine(title: L.text("思考级别"), detail: setup["thinkingNote"].str) {
            if !setup["thinkings"].array.isEmpty {
                Choice(label: L.text("思考级别"), choices: setup["thinkings"].array.map { ($0["id"].str, $0["label"].str) }, picked: setup["thinking"].str, look: .field) { level in
                    Task { await steward.setStewardThinking(level) }
                }
            }
        }
    }
}

/// What the person calls the steward: the sidebar and its page say it, and so does it. Empty means
/// the default, which the field shows greyed (`shown`). Saved as the field is left.
private struct StewardNameLine: View {
    let steward: StewardStore
    /// What the person saved; empty for none.
    let name: String
    /// The name in use.
    let shown: String
    @Local private var draft = ""
    @FocusState private var typing: Bool

    var body: some View {
        SettingLine(title: L.text("名字"), detail: L.text("侧栏和页面上都用它，它也这么称呼自己；留空用默认的。")) {
            TextField(shown, text: $draft).field().frame(width: 180)
                .focused($typing)
                .onSubmit(save)
                .accessibilityLabel(L.text("名字"))
        }
        .onAppear { draft = name }
        .onChange(of: name) { draft = name }
        .onChange(of: typing) { if !typing { save() } }
    }

    private func save() {
        guard draft.trimmingCharacters(in: .whitespaces) != name else { return }
        Task { await steward.setStewardName(draft) }
    }
}

/// The model the steward uses: the kind of endpoint, its address, the model and the key, saved
/// together, and once saved, to try. The key is never shown again once saved; an empty field keeps it.
private struct StewardModelForm: View {
    let steward: StewardStore
    let setup: JSON
    @Local private var api = ""
    @Local private var baseUrl = ""
    @Local private var model = ""
    @Local private var key = ""
    @Local private var saving = false
    private static let field: CGFloat = 290

    /// The format picked, as the server words it.
    private var chosen: JSON { setup["apis"].array.first { $0["api"].str == api } ?? .null }
    private var dirty: Bool { api != setup["api"].str || baseUrl != setup["baseUrl"].str || model != setup["model"].str || !key.isEmpty }
    private var whole: Bool { !model.trimmingCharacters(in: .whitespaces).isEmpty && (setup["keySet"].truthy || !key.isEmpty) }

    var body: some View {
        Group {
            SettingLine(title: L.text("接口类型")) {
                Choice(label: L.text("接口类型"), choices: setup["apis"].array.map { ($0["api"].str, $0["label"].str) }, picked: api, look: .field, width: 360) { api = $0 }
            }
            SettingLine(title: L.text("地址"), detail: chosen["detail"].str) {
                TextField(chosen["urlHint"].str, text: $baseUrl).font(.mono).field().frame(width: Self.field).accessibilityLabel(L.text("地址"))
            }
            SettingLine(title: L.text("模型名")) {
                TextField(chosen["modelHint"].str, text: $model).font(.mono).field().frame(width: Self.field).accessibilityLabel(L.text("模型名"))
            }
            SettingLine(title: L.text("密钥"), detail: L.text("存在这台 Mac 上，保存后不再显示。")) {
                SecureField(setup["keySet"].truthy ? L.text("已保存，留空不改") : L.text("API 密钥"), text: $key).font(.mono).field().frame(width: Self.field)
                    .accessibilityLabel(L.text("密钥"))
            }
            HStack(spacing: 20) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(L.text("连接"))
                    tried.font(.note).foregroundStyle(Color.faint)
                }
                Spacer(minLength: 0)
                HStack(spacing: 8) {
                    if setup["consented"].string != nil && setup["keySet"].truthy && !setup["model"].str.isEmpty {
                        Button(L.text("试连")) { Task { await steward.testSteward() } }
                            .buttonStyle(.line).disabled(dirty || steward.stewardTesting != nil)
                    }
                    Button(L.text("保存")) { save() }.buttonStyle(.primary).disabled(saving || !dirty || !whole)
                }
                .controlSize(.small)
            }
            .settingLine()
        }
        .onAppear(perform: reset)
        .onChange(of: setup) { if !saving, !dirty { reset() } }
    }

    /// How the last try went, or the one under way with its seconds, so the person sees how fast the
    /// model answers.
    @ViewBuilder private var tried: some View {
        if let testing = steward.stewardTesting {
            TimelineView(.periodic(from: testing, by: 0.1)) { ctx in
                Text(L.text("正在试连… \(String(format: "%.1f", ctx.date.timeIntervalSince(testing))) 秒")).monospacedDigit()
            }
        } else if let result = steward.stewardTest {
            Text(result["text"].str).foregroundStyle(result["ok"].truthy ? Color.add : .del).selectable().fixedSize(horizontal: false, vertical: true)
        } else {
            Text(dirty ? L.text("改过，还没保存。") : L.text("让模型回一句话，看设置对不对、有多快。"))
        }
    }

    private func save() {
        $saving.run {
            var body: JSON = ["api": JSON(api), "baseUrl": JSON(baseUrl), "model": JSON(model)]
            if !key.isEmpty { body["key"] = JSON(key) }
            if await steward.saveStewardSettings(body) { reset() }
        }
    }

    private func reset() {
        api = setup["api"].str
        baseUrl = setup["baseUrl"].str
        model = setup["model"].str
        key = ""
    }
}

/// Who the steward knows the person to be: what their connected accounts say (removed with the
/// account), and the names and addresses they added, each to remove; a field adds one.
// @project-doc docs/domains/20261206-steward_sources.md#privacy
private struct StewardMe: View {
    let steward: StewardStore
    let privacy: JSON
    @Local private var draft = ""

    var body: some View {
        let me = privacy["me"].array
        VStack(alignment: .leading, spacing: 10) {
            TwoLines(L.text("这些都是我"), L.text("管家靠它们分清你说的、你答应的和别人对你说的。连接的账号自动加上；工作邮箱、常用的称呼可以自己加。"))
            FlowLayout(spacing: 6) {
                ForEach(me, id: \.self) { m in
                    HStack(spacing: 8) {
                        Text(m["text"].str).selectable()
                        if m["auto"].truthy {
                            Text(m["from"].str).foregroundStyle(Color.faint)
                        } else {
                            Button(L.text("去掉")) { Task { await save(mine.filter { $0 != m["text"] }) } }
                                .buttonStyle(.textLink).foregroundStyle(Color.faint)
                                .accessibilityLabel(L.text("去掉 \(m["text"].str)"))
                        }
                    }
                    .mark()
                }
            }
            HStack(spacing: 8) {
                TextField(L.text("加一个邮箱或名字"), text: $draft).field().frame(maxWidth: 260).onSubmit(add)
                Button(L.text("添加"), action: add).buttonStyle(.line).disabled(draft.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .settingLine()
    }

    /// The ones the person added; the others follow the accounts.
    private var mine: [JSON] { privacy["me"].array.filter { !$0["auto"].truthy }.map { $0["text"] } }

    private func add() {
        let text = draft
        Task { if await save(mine + [JSON(text)]) { draft = "" } }
    }

    @discardableResult private func save(_ me: [JSON]) async -> Bool {
        await steward.saveStewardPrivacy(["me": .array(me)])
    }
}
