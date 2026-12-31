import AppKit
import JanusBase
import JanusDesign
import JanusPlatform
import JanusState
import SwiftUI

/// Settings › 关于: the app itself, apart from its preferences, in three parts: which version it is and
/// what comes after it (`UpdateHead`), how it updates, and help. Other places open it at a part through
/// `AppStore.settingsSection`: the update badge and "Check for Updates…" at the top, Help › 反馈问题… at
/// the box to write in.
struct AboutSettingsView: View {
    let store: AppStore

    var body: some View {
        ScrollViewReader { proxy in
            SettingsPage(L.text("关于")) {
                Color.clear.frame(height: 0).id(SettingsSection.updates)
                UpdateHead(store: store, updater: store.services.updater)
                UpdateSettings(updater: store.services.updater)
                SettingsBlock(L.text("帮助")) {
                    WayRow(L.text("重看新手引导"), help: L.text("复制一句话交给你电脑上的 Agent，由它配好 Janus")) { store.replayGuide() }
                    WayRow(L.text("开始使用清单"), help: L.text("从接入 Agent 到看第一个结果的几步，做到哪了自动打勾")) { Task { await store.showGetStarted() } }
                    WayRow(L.text("反馈问题"), help: L.text("到 GitHub 上提。第一行做标题。"), open: store.feedbackOpen, last: true) {
                        withAnimation(Motion.quick) { if store.feedbackOpen { store.feedbackOpen = false } else { store.writeFeedback() } }
                    }
                    .id(SettingsSection.feedback)
                    if store.feedbackOpen { FeedbackView(store: store) }
                }
            }
            .scrollsOnce(proxy, to: Bindable(store).settingsSection, top: .updates)
        }
        .onDisappear { store.leaveFeedback() }
    }
}

/// 反馈: a line or a few about a problem or a wish, sent on as a GitHub issue (`Feedback`). What was
/// written stays while other pages show and is cleared once it goes.
struct FeedbackView: View {
    let store: AppStore

    var body: some View {
        let empty = store.feedbackText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        VStack(alignment: .leading, spacing: 12) {
            TextArea(text: Bindable(store).feedbackText, placeholder: L.text("遇到了什么问题，或者想要什么。第一行做标题"), minHeight: 120, label: L.text("反馈问题"),
                     typing: Bindable(store).feedbackTyping)
            HStack(spacing: 16) {
                Text(L.text("会附上：\(Feedback.info(version: store.services.updater.current))"))
                    .font(.note).foregroundStyle(Color.faint).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                Button(L.text("去 GitHub 提交")) { store.sendFeedback(store.feedbackText) }
                    .buttonStyle(.primary)
                    .disabled(empty)
                    .help(empty ? L.text("先写点什么") : L.text("在浏览器打开 GitHub 的新建 issue 页，内容已填好，登录后点提交"))
            }
        }
        .padding(.top, 4)
    }
}
