import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// Settings › 关于: the app itself, apart from its preferences: the version and its updates, the
/// guide again, and feedback. Other places open it at a section through `AppStore.settingsSection`:
/// the update badge and "Check for Updates…" at 更新, Help › 反馈问题… at 反馈.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings
struct AboutSettingsView: View {
    let store: AppStore

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    SectionTitle(title: L.text("更新")).id(SettingsSection.updates)
                    UpdatesView(store: store, updater: store.services.updater)
                    SettingRow(title: L.text("新手引导"), detail: L.text("复制一句话交给你电脑上的 Agent，由它配好 Janus")) {
                        Button(L.text("重新看一遍")) { store.replayGuide() }
                    }
                    SectionTitle(title: L.text("反馈")).id(SettingsSection.feedback)
                    FeedbackView(store: store)
                }
                .frame(maxWidth: 760, alignment: .leading)
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .topLeading)
            }
            .scrollsOnce(proxy, to: Binding(get: { store.settingsSection }, set: { store.settingsSection = $0 }))
        }
    }
}
