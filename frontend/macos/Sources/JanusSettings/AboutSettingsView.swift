import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusState
import SwiftUI

/// Settings › 关于: the app itself, apart from its preferences: its version and its updates
/// (`UpdatesView`); then, apart from them, the guide and the first steps again and feedback. Other places open it at a part through
/// `AppStore.settingsSection`: the update badge and "Check for Updates…" at 更新, Help › 反馈问题… at
/// 反馈.
struct AboutSettingsView: View {
    let store: AppStore

    var body: some View {
        ScrollViewReader { proxy in
            SettingsPage(L.text("关于")) {
                Color.clear.frame(height: 0).id(SettingsSection.updates)
                UpdatesView(store: store, updater: store.services.updater)
                SettingsBlock(L.text("帮助")) {
                    SettingsRow(L.text("新手引导"), L.text("复制一句话交给你电脑上的 Agent，由它配好 Janus")) {
                        Button(L.text("重新看一遍")) { store.replayGuide() }.buttonStyle(.line).controlSize(.small)
                    }
                    SettingsRow(L.text("开始使用清单"), L.text("从接入 Agent 到看第一个结果的几步，做到哪了自动打勾")) {
                        Button(L.text("打开清单")) { Task { await store.showGetStarted() } }.buttonStyle(.line).controlSize(.small)
                    }
                }
                FeedbackView(store: store).id(SettingsSection.feedback)
            }
            .scrollsOnce(proxy, to: Bindable(store).settingsSection, top: .updates)
        }
    }
}

/// 反馈: a line or a few about a problem or a wish, sent on as a GitHub issue (`Feedback`). What was
/// written stays while other pages show and is cleared once it goes.
struct FeedbackView: View {
    let store: AppStore

    var body: some View {
        let empty = store.feedbackText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        SettingsBlock(L.text("反馈问题"), note: L.text("到 GitHub 上提。第一行做标题。")) {
            TextArea(text: Bindable(store).feedbackText, placeholder: L.text("遇到了什么问题，或者想要什么"), minHeight: 120, label: L.text("反馈问题"))
            HStack(spacing: 16) {
                Text(L.text("会附上：\(Feedback.info(version: store.services.updater.current))"))
                    .font(.note).foregroundStyle(Color.faint).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                Button(L.text("去 GitHub 提交")) { store.sendFeedback(store.feedbackText) }
                    .buttonStyle(.fill)
                    .disabled(empty)
                    .help(empty ? L.text("先写点什么") : L.text("在浏览器打开 GitHub 的新建 issue 页，内容已填好，登录后点提交"))
            }
            .padding(.top, 12)
        }
    }
}
