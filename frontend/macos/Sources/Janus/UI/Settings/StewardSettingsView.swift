import SwiftUI

/// Settings › 管家: everything the person sets about the steward, in one pane: its name and model,
/// WeChat, the daily brief, how often it looks over what came in, proactive reminders and quiet
/// hours, which teams it may pass work to, and privacy. Its pages keep what it reads and writes
/// (sources, briefs, the wiki, the log); where they say how something is set, a button opens this
/// pane at that section (`AppStore.openSettings(_: SettingsSection)`). Every line and choice is the
/// server's view (`GET /api/steward`); each part saves on its own.
// @project-doc docs/architecture/20261031-frontend.md#steward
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
            SectionTitle(title: L.text("每日简报"), subtitle: L.text("按 Janus 的时区（\(store.timeZone?["using"].string ?? NSTimeZone.default.identifier)）"))
                .id(SettingsSection.brief)
            Card { StewardBriefSettings(store: store, setup: setup) }
            if view["wiki"]["status"] != .null {
                SectionTitle(title: "Wiki").id(SettingsSection.organize)
                Card { organize(setup, note: view["wiki"]["status"]["note"].str) }
            }
            SectionTitle(title: L.text("主动提醒")).id(SettingsSection.proactive)
            Card { StewardProactive(store: store, setup: setup, caption: view["seen"]["caption"].str) }
            SectionTitle(title: L.text("哪些团队可以协作"), subtitle: view["teams"]["note"].str).id(SettingsSection.teams)
            StewardTeamChoices(store: store, teams: view["teams"])
            SectionTitle(title: L.text("隐私"))
            Card { StewardPrivacy(store: store, setup: setup) }
        }
        .frame(maxWidth: 760, alignment: .leading)
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }

    /// How often it looks over what came in, and what a look and the nightly inspection do.
    private func organize(_ setup: JSON, note: String) -> some View {
        SettingRow(title: L.text("多久整理一次"), detail: note, font: .body) {
            Picker(L.text("多久整理一次"), selection: Binding(get: { setup["organizeMinutes"].int ?? 0 },
                                                       set: { m in Task { await store.setStewardOrganize(minutes: m) } })) {
                ForEach(setup["organizeChoices"].array, id: \.self) { c in Text(c["label"].str).tag(c["minutes"].int ?? 0) }
            }
            .labelsHidden().fixedSize()
        }
    }
}

/// The daily brief: its switch and time, and where else each brief goes. Saved by 「保存」, which
/// stays off until something differs from what is saved. The view's `setup` gives `briefAt`
/// (`HH:MM`, or empty for none), `briefDefault` (the time it takes when switched back on) and
/// `briefTo`, a row per channel with the settings field that saves it.
struct StewardBriefSettings: View {
    let store: AppStore
    let setup: JSON
    @Local private var on = true
    /// Each `briefTo` row's choice, by its field.
    @Local private var to: [String: Bool] = [:]
    @Local private var hour = 8
    @Local private var minute = 30
    @Local private var saving = false

    private var at: String { on ? String(format: "%02d:%02d", hour, minute) : "" }
    private var dirty: Bool {
        at != setup["briefAt"].str || setup["briefTo"].array.contains { (to[$0["field"].str] ?? false) != $0["on"].truthy }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SettingRow(title: L.text("每天写一份"), detail: setup["briefLine"].str, font: .body) {
                HStack(spacing: 10) {
                    if on { ClockPicker(hour: $hour, minute: $minute) }
                    Toggle(L.text("每天写一份"), isOn: $on).toggleStyle(.switch).labelsHidden()
                }
            }
            ForEach(setup["briefTo"].array, id: \.["field"].str) { c in
                Divider()
                SettingRow(title: L.text("同时发到\(c["label"].str)"), detail: c["note"].str, font: .body) {
                    Toggle(c["label"].str, isOn: Binding(get: { to[c["field"].str] ?? false }, set: { to[c["field"].str] = $0 }))
                        .toggleStyle(.switch).labelsHidden()
                        .disabled(!c["enabled"].truthy)
                }
            }
            if dirty {
                HStack {
                    Spacer()
                    Button(L.text("还原"), action: reset)
                    Button(L.text("保存"), action: save).buttonStyle(.primary).disabled(saving)
                }
            }
        }
        .onAppear(perform: reset)
        .onChange(of: setup) { reset() }
    }

    /// Back to what is saved: the brief off, or on at the saved time (the default when off).
    private func reset() {
        let saved = setup["briefAt"].str
        on = !saved.isEmpty
        to = Dictionary(uniqueKeysWithValues: setup["briefTo"].array.map { ($0["field"].str, $0["on"].truthy) })
        let parts = (saved.isEmpty ? setup["briefDefault"].str : saved).split(separator: ":").compactMap { Int($0) }
        guard parts.count == 2 else { return }
        (hour, minute) = (parts[0], parts[1])
    }

    private func save() {
        saving = true
        Task {
            await store.setStewardBrief(at: at, to: to)
            saving = false
        }
    }
}

/// Each workspace with whether the steward may pass work to its team (each change saves at once).
struct StewardTeamChoices: View {
    let store: AppStore
    /// The view's `teams`: `rows`, a workspace each with its `access`, and the `choices`.
    let teams: JSON

    var body: some View {
        let options = teams["choices"].array
        Card {
            let rows = teams["rows"].array
            if rows.isEmpty {
                Text(L.text("还没有工作区")).foregroundStyle(.secondary)
            }
            ForEach(Array(rows.enumerated()), id: \.element["id"].str) { i, w in
                if i > 0 { Divider() }
                let picked = options.first { $0["access"] == w["access"] }
                SettingRow(title: w["name"].str, detail: picked?["detail"].str ?? "", font: .body) {
                    Picker(L.text("管家能不能把事交给「\(w["name"].str)」"), selection: Binding(
                        get: { w["access"].str },
                        set: { a in Task { await store.setStewardTeam(w["id"].str, access: a) } }
                    )) {
                        ForEach(options, id: \.["access"].str) { c in Text(c["label"].str).tag(c["access"].str) }
                    }
                    .pickerStyle(.segmented).labelsHidden().fixedSize()
                }
                .help(w["path"].str)
            }
        }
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
