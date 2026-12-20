import JanusBase
import JanusDesign
import SwiftUI

/// Settings › 管家: what is set about the steward as a whole, apart from any one of its pages: its
/// name, model and how hard it thinks, WeChat, the library, and privacy. What belongs to a page is set on it: the daily brief's time
/// on the briefs page, how often it organizes on the wiki, proactive reminders on the notifications
/// source, which teams it may pass work to on the teams page. Every line and choice is the server's
/// view (`GET /api/steward`); each part saves on its own.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_settings
struct StewardSettingsView: View {
    let store: AppStore
    let steward: StewardStore

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LoadableView(state: steward.read, style: .note, store: store, retry: { await steward.loadSteward() }) { view in
                    content(view)
                }
                .padding(steward.view == nil ? 40 : 0)
            }
            .scrollsOnce(proxy, to: Binding(get: { store.settingsSection }, set: { store.settingsSection = $0 }))
        }
        .task { await steward.loadSteward() }
    }

    private func content(_ view: JSON) -> some View {
        let setup = view["setup"]
        return VStack(alignment: .leading, spacing: 16) {
            Card { StewardNameRow(steward: steward, name: setup["name"].str, shown: view["name"].str) }
            SectionTitle(title: L.text("模型"))
            Card { StewardModelForm(steward: steward, setup: setup) }
            Card { StewardThinking(steward: steward, setup: setup) }
            SectionTitle(title: L.text("微信")).id(SettingsSection.wechat)
            StewardWechat(store: store, steward: steward, w: view["wechat"])
            SectionTitle(title: L.text("资源库")).id(SettingsSection.stewardLibrary)
            Card { StewardSwitch(steward: steward, key: "library", setting: setup["library"]) }
            SectionTitle(title: L.text("Shell")).id(SettingsSection.stewardShell)
            Card { StewardSwitch(steward: steward, key: "shell", setting: setup["shell"]) }
            SectionTitle(title: L.text("隐私")).id(SettingsSection.privacy)
            Card {
                VStack(alignment: .leading, spacing: 6) {
                    StewardSwitch(steward: steward, key: "aboutYou", setting: setup["aboutYou"])
                    Text(setup["aboutYou"]["line"].str).font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Card { StewardMe(steward: steward, privacy: setup["privacy"]) }
            Card { StewardPrivacy(steward: steward, setup: setup) }
        }
        .frame(maxWidth: 760, alignment: .leading)
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }
}

/// One of the steward's switches, saved as it is switched (`key` in its settings): whether its
/// conversation may use the library's skills and MCP servers, or run commands; the title and
/// what it means are the server's.
// @project-doc docs/domains/20261202-steward.md#library
// @project-doc docs/domains/20261202-steward.md#shell
struct StewardSwitch: View {
    let steward: StewardStore
    let key: String
    let setting: JSON

    var body: some View {
        SettingRow(title: setting["label"].str, detail: setting["note"].str, font: .body) {
            Toggle(setting["label"].str, isOn: Binding(get: { setting["on"].truthy }, set: { on in
                Task { await steward.setStewardSwitch(key, on) }
            }))
            .toggleStyle(.switch).labelsHidden().controlSize(.small)
        }
    }
}

/// How hard the steward's model thinks before it answers, saved as it is picked: the levels the
/// model takes and what they mean are the server's. While they are not known, or the model
/// cannot think, the note says so and there is nothing to pick.
// @project-doc docs/domains/20261202-steward.md#thinking
struct StewardThinking: View {
    let steward: StewardStore
    let setup: JSON

    var body: some View {
        let levels = setup["thinkings"].array
        SettingRow(title: L.text("思考级别"), detail: setup["thinkingNote"].str, font: .body) {
            if !levels.isEmpty {
                Picker(L.text("思考级别"), selection: Binding(get: { setup["thinking"].str }, set: { level in
                    Task { await steward.setStewardThinking(level) }
                })) {
                    ForEach(levels, id: \.self) { t in
                        Text(t["label"].str).tag(t["id"].str)
                    }
                }
                .pickerStyle(.menu).labelsHidden().fixedSize()
            }
        }
    }
}

/// Who the steward knows the person to be: what their connected accounts say (marked, removed
/// with the account), and the names and addresses they added, each to remove; a field adds one.
// @project-doc docs/domains/20261206-steward_sources.md#privacy
struct StewardMe: View {
    let steward: StewardStore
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
                        IconButton(symbol: "minus.circle", label: L.text("删掉"), size: 11, help: L.text("删掉")) {
                            Task { await steward.saveStewardPrivacy(["me": .array(mine.filter { $0 != m["text"] })]) }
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
        Task { if await steward.saveStewardPrivacy(["me": .array(mine + [JSON(text)])]) { draft = "" } }
    }
}

/// Consent to read and send to the model, taken back here; and deleting everything it has.
struct StewardPrivacy: View {
    let steward: StewardStore
    let setup: JSON

    var body: some View {
        SettingRow(title: L.text("同意读取并发给模型"),
                   detail: setup["consented"].string.map { L.text("\($0) 同意的；撤回后管家停下。") + setup["withdrawNote"].str } ?? L.text("还没同意，管家不收集也不干活"),
                   font: .body) {
            if setup["consented"].string != nil {
                Button(L.text("撤回")) { Task { await steward.stewardConsent(false) } }
            } else {
                Button(L.text("同意")) { Task { await steward.stewardConsent(true) } }
            }
        }
        Divider()
        SettingRow(title: L.text("删除管家的全部数据"), detail: L.text("设置、密钥、信息源、收进来的内容、Wiki、跟进、对话和操作记录"), font: .body) {
            Button(L.text("全部删除…"), role: .destructive) { Task { await steward.forgetSteward() } }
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
