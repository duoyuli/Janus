import JanusBase
import JanusDesign
import JanusPeople
import JanusPlatform
import JanusState
import SwiftUI

/// Settings › 通用: the app itself, in four parts: which version it is and what comes after it
/// (`UpdateLine`), its preferences, its keys, and help. Other places open it at a part through
/// `AppStore.settingsSection`: the update badge and "Check for Updates…" at the top, Help › 反馈问题… at
/// the box to write in.
struct GeneralSettingsView: View {
    let store: AppStore

    var body: some View {
        ScrollViewReader { proxy in
            SettingsPage(L.text("通用")) {
                Color.clear.frame(height: 0).id(SettingsSection.updates)
                UpdateLine(store: store, updater: store.services.updater)
                PreferencesBlock(store: store)
                ShortcutsBlock(store: store)
                HelpBlock(store: store)
            }
            .scrollsOnce(proxy, to: Bindable(store).settingsSection, top: .updates)
        }
        .onDisappear { store.leaveFeedback() }
    }
}

/// 偏好: opening at login, language, appearance and time zone.
private struct PreferencesBlock: View {
    let store: AppStore
    @Local private var appearance = Appearance.saved

    var body: some View {
        let language = LanguageSettings.shared
        SettingsBlock(L.text("偏好")) {
            LaunchAtLoginRow(store: store)
            SettingsRow(L.text("语言"), language.selection == language.atLaunch
                        ? L.text("Janus 的界面用的语言") : L.text("打开文件夹等系统对话框，重新打开 Janus 后换成这个语言")) {
                ChoiceField(L.text("语言"), choices: AppLanguage.allCases.map { Choice(id: $0.rawValue, title: $0.title) }, chosen: language.selection.rawValue) { id in
                    guard let picked = AppLanguage(rawValue: id), picked != language.selection else { return }
                    language.selection = picked
                    Task { await store.languageChanged() }
                }
            }
            SettingsRow(L.text("外观")) {
                Segmented(Appearance.allCases, selection: $appearance, label: L.text("外观"), title: \.title)
            }
            .onChange(of: appearance) { appearance.apply() }
            TimeZoneRow(store: store)
        }
    }
}

/// 开机时打开: a switch for Janus.app as a login item, off until turned on. The state is macOS's,
/// read again whenever Janus comes to the front, since System Settings can change it too.
struct LaunchAtLoginRow: View {
    let store: AppStore
    private var login: LaunchAtLogin { store.services.launchAtLogin }

    var body: some View {
        SettingsRow(L.text("开机时打开"), detail) {
            HStack(spacing: 12) {
                if login.state == .needsApproval {
                    Button(L.text("打开系统设置")) { login.openSystemSettings() }.buttonStyle(.line).controlSize(.small)
                }
                Toggle(L.text("开机时打开"), isOn: Binding(get: { login.state == .on || login.state == .needsApproval }, set: { on in
                    do { try login.set(on) } catch { store.fail(error, context: L.text("没能设好开机时打开")) }
                }))
                .disabled(login.state == .unavailable)
            }
        }
        .onAppear { login.refresh() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in login.refresh() }
    }

    private var detail: String {
        switch login.state {
        case .off, .on: L.text("登录这台 Mac 时自动打开，值班和管家照常按时开工")
        case .needsApproval: L.text("还要在系统设置 › 通用 › 登录项里允许 Janus")
        // Only an app run from source is no Janus.app.
        case .unavailable: Backend.fromSource ? L.text("从源码运行的 Janus 不能开机时打开，用 just app 打包后可以") : L.text("这个 Janus 不能开机时打开")
        }
    }
}

/// The time zone Janus keeps time in: following the system, or one chosen. Loops wake, the
/// steward writes its brief and every time is shown by it.
struct TimeZoneRow: View {
    let store: AppStore

    var body: some View {
        let tz = store.timeZone ?? .null
        let chosen = tz["zone"].str
        let label = chosen.isEmpty ? tz["system"].str : tz["zones"].array.first { $0["id"].str == chosen }?["label"].str ?? chosen
        SettingsRow(L.text("时区"), L.text("值班、简报和界面上的时间都按它"), last: true) {
            Button { store.timeZonePick.open = true } label: { Text(verbatim: label) }
            .buttonStyle(.fieldChoice)
            .disabled(store.timeZone == nil)
            .accessibilityLabel(L.text("时区")).accessibilityValue(label)
            .popover(isPresented: Bindable(store).timeZonePick.open, width: Popover.width) { TimeZoneSearch(store: store, zone: tz) }
        }
        .task { if store.timeZone == nil { await store.loadTimeZone() } }
    }
}

/// The zones to choose from, found by typing: a part of the name (`shang`, `New_York`) or of the
/// offset (`+08`). 「跟随系统」 is first while nothing is typed. Choosing one saves it.
package struct TimeZoneSearch: View {
    let store: AppStore
    let zone: JSON
    @FocusState private var focused: Bool

    package var body: some View {
        let query = store.timeZonePick.query.trimmingCharacters(in: .whitespaces)
        let matches = TimeZoneSearch.matches(zone["zones"].array, query)
        VStack(alignment: .leading, spacing: 8) {
            TextField(L.text("搜索时区，比如 Shanghai、+08"), text: Bindable(store).timeZonePick.query)
                .field().focused($focused)
                .onSubmit { if let first = matches.first, !query.isEmpty { choose(first["id"].str) } }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    if query.isEmpty {
                        row(zone["system"].str, id: "")
                        PickDivider()
                    }
                    ForEach(matches, id: \.["id"].str) { z in row(z["label"].str, id: z["id"].str) }
                    if matches.isEmpty { EmptyNote(L.text("没有找到这个时区")).padding(9) }
                }
            }
            .frame(height: 300)
        }
        .onAppear { focused = true }
    }

    /// The zones whose label holds what was typed, case and `_` aside.
    package static func matches(_ zones: [JSON], _ query: String) -> [JSON] {
        let key = { (s: String) in s.lowercased().replacingOccurrences(of: "_", with: " ") }
        let q = key(query)
        return q.isEmpty ? zones : zones.filter { key($0["label"].str).contains(q) }
    }

    private func row(_ label: String, id: String) -> some View {
        PickRow(title: label, on: id == zone["zone"].str) { choose(id) }
    }

    private func choose(_ id: String) {
        store.timeZonePick.open = false
        store.timeZonePick.query = ""
        Task { await store.setTimeZone(id) }
    }
}
