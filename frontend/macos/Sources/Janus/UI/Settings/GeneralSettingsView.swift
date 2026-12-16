import SwiftUI

/// Settings › 通用: the app's preferences, language, time zone, appearance and the send key.
// @project-doc docs/architecture/20261206-macos_screens.md#screens_settings
struct GeneralSettingsView: View {
    let store: AppStore
    @Local private var appearance = Appearance.saved
    private var sendKey: SendKey { SendKeySetting.shared.value }

    var body: some View {
        ScrollView {
            content
        }
    }

    private var content: some View {
        // The pane opens on its settings: the sidebar beside it already says which pane this is. The
        // rows are set apart by space alone.
        VStack(alignment: .leading, spacing: 22) {
            SettingRow(title: L.text("语言"), detail: LanguageSettings.shared.selection == LanguageSettings.shared.atLaunch
                       ? L.text("Janus 的界面语言") : L.text("Janus 的界面语言。打开文件夹等系统对话框在重新打开 Janus 后换成这个语言")) {
                Picker(L.text("语言"), selection: Bindable(LanguageSettings.shared).selection) {
                    ForEach(AppLanguage.allCases, id: \.self) { item in
                        Text(verbatim: item.title).tag(item)
                    }
                }
                .labelsHidden()
                .pickerStyle(.menu)
                .controlSize(.large)
                .frame(width: 166)
                .onChange(of: LanguageSettings.shared.selection) { Task { await store.languageChanged() } }
                // The menu picker is an AppKit pop-up button that keeps the bezel it was drawn with when
                // `NSApp.appearance` changes; rebuilding it makes it follow the new appearance.
                .id(appearance)
            }
            TimeZoneRow(store: store)
            SettingRow(title: L.text("外观"), detail: L.text("Janus 的界面外观")) {
                ChoiceBar(items: Appearance.allCases, selected: appearance, label: L.text("外观"), title: \.title) {
                    appearance = $0
                    $0.apply()
                }
            }
            SettingRow(title: L.text("发送消息"), detail: L.text("输入框里发送消息的按键。\(sendKey.note)")) {
                ChoiceBar(items: SendKey.allCases, selected: sendKey, label: L.text("发送消息"), title: \.title) { SendKeySetting.shared.value = $0 }
            }
            LaunchAtLoginRow(store: store)
        }
        .frame(maxWidth: 760, alignment: .leading)
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }

}

/// 开机时打开: a switch for Janus.app as a login item, off until turned on. The state is macOS's,
/// read again whenever Janus comes to the front, since System Settings can change it too.
// @project-doc docs/architecture/20261031-frontend.md#launch_at_login
struct LaunchAtLoginRow: View {
    let store: AppStore
    private var login: LaunchAtLogin { LaunchAtLogin.shared }

    var body: some View {
        SettingRow(title: L.text("开机时打开"), detail: detail) {
            HStack(spacing: 12) {
                if login.state == .needsApproval {
                    Button(L.text("打开系统设置")) { login.openSystemSettings() }
                }
                Toggle(L.text("开机时打开"), isOn: Binding(get: { login.state == .on || login.state == .needsApproval }, set: { on in
                    do { try login.set(on) } catch { store.fail(error, context: L.text("没能设好开机时打开")) }
                }))
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .disabled(login.state == .unavailable)
            }
        }
        .onAppear { login.refresh() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in login.refresh() }
    }

    private var detail: String {
        switch login.state {
        case .off, .on: L.text("登录这台 Mac 时自动打开 Janus，值班和管家照常按时开工")
        case .needsApproval: L.text("还要在系统设置 › 通用 › 登录项里允许 Janus")
        // Only an app run from source is no Janus.app.
        case .unavailable: Backend.fromSource ? L.text("从源码运行的 Janus 不能开机时打开，用 just app 打包后可以") : L.text("这个 Janus 不能开机时打开")
        }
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
        let label = chosen.isEmpty ? tz["system"].str : tz["zones"].array.first(where: { $0["id"].str == chosen })?["label"].str ?? chosen
        let open = Binding(get: { store.timeZonePick.open }, set: { store.timeZonePick.open = $0 })
        SettingRow(title: L.text("时区"), detail: L.text("值班按时间表开工、管家写简报，以及界面上的时间都按这个时区")) {
            Button { open.wrappedValue = true } label: {
                HStack {
                    Text(verbatim: label).lineLimit(1)
                    Spacer()
                    Image(systemName: "chevron.up.chevron.down").font(.caption).foregroundStyle(.secondary)
                }
                .frame(width: 280)
            }
            .disabled(store.timeZone == nil)
            .popover(isPresented: open, arrowEdge: .bottom) { TimeZoneSearch(store: store, zone: tz) }
        }
        .task { if store.timeZone == nil { await store.loadTimeZone() } }
    }
}

/// The time zone panel's own state, kept by the store so a test can open it with a search typed.
struct TimeZonePick: Equatable {
    var open = false
    var query = ""
}

/// The zones to choose from, found by typing: a part of the name (`shang`, `New_York`) or of the
/// offset (`+08`). 「跟随系统」 is first while nothing is typed. Choosing one saves it.
struct TimeZoneSearch: View {
    let store: AppStore
    let zone: JSON
    @FocusState private var focused: Bool

    var body: some View {
        let query = store.timeZonePick.query.trimmingCharacters(in: .whitespaces)
        let matches = TimeZoneSearch.matches(zone["zones"].array, query)
        VStack(alignment: .leading, spacing: 8) {
            TextField(L.text("搜索时区，比如 Shanghai、+08"), text: Binding(get: { store.timeZonePick.query }, set: { store.timeZonePick.query = $0 }))
                .textFieldStyle(.roundedBorder).focused($focused)
                .onSubmit { if let first = matches.first, !query.isEmpty { choose(first["id"].str) } }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    if query.isEmpty {
                        row(zone["system"].str, id: "")
                        Divider().padding(.vertical, 4)
                    }
                    ForEach(matches, id: \.["id"].str) { z in row(z["label"].str, id: z["id"].str) }
                    if matches.isEmpty {
                        Text(L.text("没有找到这个时区")).font(.callout).foregroundStyle(.secondary).padding(8)
                    }
                }
            }
            .frame(height: 300)
        }
        .popoverBody()
        .onAppear { focused = true }
    }

    /// The zones whose label holds what was typed, case and `_` aside.
    static func matches(_ zones: [JSON], _ query: String) -> [JSON] {
        let key = { (s: String) in s.lowercased().replacingOccurrences(of: "_", with: " ") }
        let q = key(query)
        return q.isEmpty ? zones : zones.filter { key($0["label"].str).contains(q) }
    }

    private func row(_ label: String, id: String) -> some View {
        let picked = id == zone["zone"].str
        return Button { choose(id) } label: {
            HStack {
                Text(verbatim: label).lineLimit(1)
                Spacer()
                if picked { Image(systemName: "checkmark").foregroundStyle(Color.accentColor) }
            }
            .padding(.horizontal, 8).padding(.vertical, 5)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func choose(_ id: String) {
        store.timeZonePick.open = false
        store.timeZonePick.query = ""
        Task { await store.setTimeZone(id) }
    }
}
