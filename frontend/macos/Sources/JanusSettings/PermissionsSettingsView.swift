import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// Settings › 权限: the macOS permissions Janus needs, then what of the person's home folder agents
/// may use (本机环境). The notification source's 「打开权限设置」 opens this pane; other places open
/// it at 本机环境 through `AppStore.settingsSection`.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings
struct PermissionsSettingsView: View {
    let store: AppStore
    let devices: DevicesStore

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    SectionTitle(title: L.text("macOS 权限"))
                    MacPermissionsView(permissions: store.permissions)
                    Divider()
                    SectionTitle(title: L.text("本机环境")).id(SettingsSection.hostEnv)
                    HostEnvView(store: store, devices: devices)
                }
                .frame(maxWidth: 760, alignment: .leading)
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .topLeading)
            }
            .scrollsOnce(proxy, to: Binding(get: { store.settingsSection }, set: { store.settingsSection = $0 }))
        }
    }
}
