import JanusBase
import JanusDesign
import JanusPeople
import JanusPlatform
import JanusState
import SwiftUI

/// Settings › 通用: the app's preferences: language, time zone, appearance, the send key, opening
/// at login, and whether other devices may open the Artifact pages.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings
struct GeneralSettingsView: View {
    let store: AppStore
    @Local private var appearance = Appearance.saved

    var body: some View {
        let language = LanguageSettings.shared, sendKey = store.services.sendKey
        SettingsPage(L.text("通用")) {
            SettingsRow(L.text("语言"), language.selection == language.atLaunch
                        ? L.text("Janus 的界面用的语言") : L.text("打开文件夹等系统对话框，重新打开 Janus 后换成这个语言")) {
                ChoiceField(L.text("语言"), choices: AppLanguage.allCases.map { Choice(id: $0.rawValue, title: $0.title) }, chosen: language.selection.rawValue) { id in
                    guard let picked = AppLanguage(rawValue: id), picked != language.selection else { return }
                    language.selection = picked
                    Task { await store.languageChanged() }
                }
            }
            TimeZoneRow(store: store)
            SettingsRow(L.text("外观")) {
                Segmented(Appearance.allCases, selection: $appearance, label: L.text("外观"), title: \.title)
            }
            .onChange(of: appearance) { appearance.apply() }
            SettingsRow(L.text("发送消息"), sendKey.value.note) {
                Segmented(SendKey.allCases.reversed(), selection: Bindable(sendKey).value, label: L.text("发送消息"), title: \.title)
            }
            LaunchAtLoginRow(store: store)
            OtherDevicesRow(store: store)
        }
    }
}

/// 开机时打开: a switch for Janus.app as a login item, off until turned on. The state is macOS's,
/// read again whenever Janus comes to the front, since System Settings can change it too.
// @project-doc docs/architecture/20261031-frontend.md#launch_at_login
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

/// 在别的设备上看 Artifact: whether the Artifact pages open on other devices, on until turned off. What
/// it says is the server's: what it does, or why no device gets through (its port taken), read again
/// whenever Janus comes to the front.
// @project-doc docs/domains/20261209-artifacts.md#other_devices
struct OtherDevicesRow: View {
    let store: AppStore

    var body: some View {
        let on = store.otherDevices?["enabled"].bool == true
        SettingsRow(L.text("在别的设备上看 Artifact"), store.otherDevices?["detail"].str ?? "") {
            Toggle(L.text("在别的设备上看 Artifact"), isOn: Binding(get: { on }, set: { enabled in Task { await store.setOtherDevices(enabled) } }))
                .disabled(store.otherDevices == nil)
        }
        .task { await store.loadOtherDevices() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in Task { await store.loadOtherDevices() } }
    }
}

/// The time zone Janus keeps time in: following the system, or one chosen. Loops wake, the
/// steward writes its brief and every time is shown by it.
// @project-doc docs/architecture/20261031-frontend.md#ui_time_zone
struct TimeZoneRow: View {
    let store: AppStore

    var body: some View {
        let tz = store.timeZone ?? .null
        let chosen = tz["zone"].str
        let label = chosen.isEmpty ? tz["system"].str : tz["zones"].array.first { $0["id"].str == chosen }?["label"].str ?? chosen
        SettingsRow(L.text("时区"), L.text("值班、简报和界面上的时间都按它")) {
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
