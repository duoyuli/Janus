import SwiftUI

/// Settings › 通用: language, time zone, appearance and the send key, then the update section and 权限: the macOS
/// permissions Janus needs, and what of the person's home folder agents may use (本机环境). Other places
/// (the update badge, "Check for Updates…") open this pane at a section through `AppStore.generalSection`.
// @project-doc docs/architecture/20261031-frontend.md#screens
struct GeneralSettingsView: View {
    let store: AppStore
    @Local private var appearance = Appearance.saved
    private var sendKey: SendKey { SendKeySetting.shared.value }

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                content
            }
            .onAppear { scroll(proxy) }
            .onChange(of: store.generalSection) { scroll(proxy) }
        }
    }

    private func scroll(_ proxy: ScrollViewProxy) {
        guard let section = store.generalSection else { return }
        store.generalSection = nil
        // On first appearance the sections are laid out after this call; scroll on the next turn.
        DispatchQueue.main.async { withAnimation { proxy.scrollTo(section, anchor: .top) } }
    }

    private var content: some View {
        // The pane opens on its settings: the sidebar beside it already says which pane this is.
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
            Divider()
            TimeZoneRow(store: store)
            Divider()
            SettingRow(title: L.text("外观"), detail: L.text("Janus 的界面外观")) {
                ChoiceBar(items: Appearance.allCases, selected: appearance, label: L.text("外观"), title: \.title) {
                    appearance = $0
                    $0.apply()
                }
            }
            Divider()
            SettingRow(title: L.text("发送消息"), detail: L.text("输入框里发送消息的按键。\(sendKey.note)")) {
                ChoiceBar(items: SendKey.allCases, selected: sendKey, label: L.text("发送消息"), title: \.title) { SendKeySetting.shared.value = $0 }
            }
            Divider()
            sectionTitle(L.text("更新"))
                .id(GeneralSection.updates)
            UpdatesView()
            Divider()
            sectionTitle(L.text("权限"))
                .id(GeneralSection.permissions)
            Text(L.text("macOS 权限")).font(.headline)
            MacPermissionsView(permissions: store.permissions)
            Text(L.text("本机环境")).font(.headline).padding(.top, 10)
                .id(GeneralSection.hostEnv)
            HostEnvView(store: store)
        }
        .frame(maxWidth: 760, alignment: .leading)
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .topLeading)
    }

    private func sectionTitle(_ title: String) -> some View {
        SectionTitle(title: title).padding(.top, 6)
    }

}

/// The time zone Janus keeps time in: following the system, or one chosen. Loops wake, the
/// assistant writes its brief and every time is shown by it.
// @project-doc docs/architecture/20261031-frontend.md#ui_time_zone
struct TimeZoneRow: View {
    let store: AppStore

    var body: some View {
        let tz = store.timeZone ?? .null
        SettingRow(title: L.text("时区"), detail: L.text("值班按时间表开工、助理写简报，以及界面上的时间都按这个时区")) {
            Picker(L.text("时区"), selection: Binding(get: { tz["zone"].str }, set: { z in Task { await store.setTimeZone(z) } })) {
                Text(tz["system"].str).tag("")
                Divider()
                ForEach(tz["zones"].array, id: \.["id"].str) { z in
                    Text(verbatim: z["label"].str).tag(z["id"].str)
                }
            }
            .labelsHidden()
            .pickerStyle(.menu)
            .frame(width: 300)
            .disabled(store.timeZone == nil)
        }
        .task { if store.timeZone == nil { await store.loadTimeZone() } }
    }
}
