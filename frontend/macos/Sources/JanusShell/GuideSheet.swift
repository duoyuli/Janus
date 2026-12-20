import JanusBase
import JanusDesign
import JanusSettings
import JanusState
import SwiftUI

/// The guide: one page with the two ways in. 「观看演示」 plays the demonstration (`Tour`), how the
/// parts of Janus work together, on recorded data; below it, setting Janus up is handed to an agent
/// on this Mac: it shows the line the server gives (`byAgent.prompt`, with this Janus's own path) and copies it;
/// a switch at the top changes the app's language at once, since a new Janus opens here before
/// the person has found Settings. Esc or 「自己来配」 closes it.
// @project-doc docs/architecture/20261217-macos_onboarding.md#guide
struct GuideSheet: View {
    let stores: AppStores
    private var store: AppStore { stores.root }

    var body: some View {
        SheetLayout(title: L.text("欢迎来到 Janus"), subtitle: L.text("你定目标，一支 Agent 团队替你干活。")) {
            EmptyView()
        } trailing: {
            GuideLanguage(store: store)
        } content: {
            VStack(alignment: .leading, spacing: 14) {
                Card(tint: .accent) {
                    HStack(alignment: .center, spacing: 14) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(L.text("先看看 Janus 怎么干活")).font(.headline)
                            Text(L.text("两分钟，用演示数据走一遍：管家记下你说的事，团队把它做完并拿出证据，你在收件箱里拍板。不连模型，也不碰你的东西。"))
                                .font(.callout).foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        Spacer(minLength: 0)
                        Button(L.text("观看演示")) {
                            store.closeGuide()
                            stores.startTour()
                        }
                    }
                }
                Text(L.text("最快的配法：找一个你电脑上的 Agent（比如终端里的 Claude Code 或 Codex），把下面这句话发给它，照它说的做。"))
                    .fixedSize(horizontal: false, vertical: true)
                AgentSetupLine(store: store)
                Text(L.text("配置时保持 Janus 开着。想自己配，在「设置 › Agent」里添加 Agent；想再看这一页，在「设置 › 关于 › 新手引导」。"))
                    .font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        } footer: {
            Button(L.text("自己来配")) { store.closeGuide() }
            Spacer(minLength: 0)
            Button(L.text("复制这句话")) {
                store.copySetupLine()
                store.closeGuide()
            }
            .buttonStyle(.primary)
            .keyboardShortcut(.defaultAction)
            .disabled(store.byAgent["prompt"].str.isEmpty)
        }
        .onExitCommand { store.closeGuide() }
        .frame(minWidth: 580, idealWidth: 620, minHeight: 420, idealHeight: 440)
    }
}

/// 中文 or English, switched right in the guide: the same choice as Settings › 通用 › 语言.
/// Following the system shows as the language it resolves to.
private struct GuideLanguage: View {
    let store: AppStore

    var body: some View {
        let picked = Binding<AppLanguage>(
            get: { L.serverLanguage == "en" ? .english : .chinese },
            set: { language in Task { await store.chooseLanguage(language) } })
        Picker(selection: picked) {
            Text(verbatim: "中文").tag(AppLanguage.chinese)
            Text(verbatim: "English").tag(AppLanguage.english)
        } label: {
            Text(verbatim: "中文 / English")
        }
        .pickerStyle(.segmented).labelsHidden().fixedSize()
    }
}
