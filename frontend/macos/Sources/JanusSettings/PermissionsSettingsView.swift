import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// Settings › 权限: the macOS permissions Janus needs, then what of the person's home folder is
/// not shared with agents, and a command to try there. The notification source's 「打开权限设置」 opens this
/// page; other places open it at 不带给 Agent 的路径 through `AppStore.settingsSection`.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings
struct PermissionsSettingsView: View {
    let store: AppStore
    let hostEnv: HostEnvStore

    var body: some View {
        ScrollViewReader { proxy in
            SettingsPage(L.text("权限")) {
                SettingsBlock(L.text("macOS 权限"), first: true) { MacPermissionsView(permissions: store.permissions) }
                HostEnvView(store: store, hostEnv: hostEnv).id(SettingsSection.hostEnv)
            }
            .scrollsOnce(proxy, to: Bindable(store).settingsSection)
        }
    }
}
