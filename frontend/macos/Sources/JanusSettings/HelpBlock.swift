import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// 帮助: the guide and the list of first steps again, and a word to us. Help › 反馈问题… opens the page at the
/// box to write in (`AppStore.settingsSection`).
struct HelpBlock: View {
    let store: AppStore

    var body: some View {
        SettingsBlock(L.text("帮助")) {
            OpenRow(L.text("重看新手引导"), L.text("复制一句话交给你电脑上的 Agent，由它配好 Janus")) { store.replayGuide() }
            OpenRow(L.text("开始使用清单"), L.text("从接入 Agent 到看第一个结果的几步，做到哪了自动打勾")) { Task { await store.showGetStarted() } }
            OpenRow(L.text("反馈问题"), L.text("到 GitHub 上提。第一行做标题。"), open: store.feedbackOpen, last: !store.feedbackOpen) {
                if store.feedbackOpen { store.feedbackOpen = false } else { store.writeFeedback() }
            }
            .id(SettingsSection.feedback)
            if store.feedbackOpen { FeedbackView(store: store) }
        }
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
        .padding(.top, 12)
    }
}
