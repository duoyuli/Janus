import SwiftUI

/// The guide: one page that hands setting Janus up to an agent on this Mac. It says what to do,
/// shows the line the server gives (`byAgent.prompt`, with this Janus's own path) and copies it;
/// a switch at the top changes the app's language at once, since a new Janus opens here before
/// the person has found Settings. Esc or 「自己来配」 closes it.
// @project-doc docs/architecture/20261206-macos_screens.md#guide
struct GuideSheet: View {
    let store: AppStore

    var body: some View {
        SheetLayout(title: L.text("欢迎来到 Janus"), subtitle: L.text("你定目标，一支 Agent 团队替你干活。")) {
            EmptyView()
        } trailing: {
            GuideLanguage(store: store)
        } content: {
            VStack(alignment: .leading, spacing: 14) {
                Text(L.text("最快的配法：找一个你电脑上的 Agent（比如终端里的 Claude Code 或 Codex），把下面这句话发给它，照它说的做。"))
                    .fixedSize(horizontal: false, vertical: true)
                AgentSetupLine(store: store)
                Text(L.text("配置时保持 Janus 开着。想自己配，在「设置 › Agent」里添加 Agent；想再看这一页，在「设置 › 关于 › 新手引导」。"))
                    .font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        } footer: {
            Button(L.text("自己来配")) { store.guide.close() }
            Spacer(minLength: 0)
            Button(L.text("复制这句话")) {
                store.copySetupLine()
                store.guide.close()
            }
            .buttonStyle(.primary)
            .keyboardShortcut(.defaultAction)
            .disabled(store.byAgent["prompt"].str.isEmpty)
        }
        .onExitCommand { store.guide.close() }
        .frame(minWidth: 560, idealWidth: 600, minHeight: 320, idealHeight: 340)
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
