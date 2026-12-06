import SwiftUI

/// Settings › 管家: what is set about the steward as a whole, apart from any one of its pages: its
/// name and model, WeChat, and privacy. What belongs to a page is set on it: the daily brief's time
/// on the briefs page, how often it organizes on the wiki, proactive reminders on the notifications
/// source, which teams it may pass work to on the teams page. Every line and choice is the server's
/// view (`GET /api/steward`); each part saves on its own.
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
            SectionTitle(title: L.text("隐私"))
            Card { StewardPrivacy(store: store, setup: setup) }
        }
        .frame(maxWidth: 760, alignment: .leading)
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .topLeading)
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
