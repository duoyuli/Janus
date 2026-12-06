import SwiftUI

/// Settings › 反馈: a line or a few about a problem or a wish, sent on as a GitHub issue (`Feedback`).
/// Help › 反馈问题… opens it; what was written stays while other panes show and is cleared once it goes.
// @project-doc docs/architecture/20261031-frontend.md#feedback
struct FeedbackView: View {
    let store: AppStore
    @AppStorage("janus.feedbackInfo", store: .janus) private var withInfo = true

    private var empty: Bool { store.feedbackText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text(L.text("写下问题或想法，在 GitHub 上提交成一个 issue"))
                    .font(.callout).foregroundStyle(.secondary)
                FormField(L.text("想说什么"), hint: L.text("第一行做标题")) {
                    TextArea(text: Binding(get: { store.feedbackText }, set: { store.feedbackText = $0 }),
                             placeholder: L.text("遇到了什么问题，或者想要什么"), minHeight: 200)
                }
                VStack(alignment: .leading, spacing: 4) {
                    Toggle(L.text("附上版本和系统信息"), isOn: $withInfo)
                    Text(verbatim: Feedback.info(version: Updater.shared.current))
                        .font(.caption).foregroundStyle(.secondary).padding(.leading, 20)
                }
                HStack {
                    Spacer()
                    Button(L.text("去 GitHub 提交")) { store.sendFeedback(store.feedbackText, withInfo: withInfo) }
                        .buttonStyle(.primary)
                        .disabled(empty)
                        .help(empty ? L.text("先写点什么") : L.text("在浏览器打开 GitHub 的新建 issue 页，内容已填好，登录后点提交"))
                }
            }
            .frame(maxWidth: 760, alignment: .leading)
            .padding(20)
            .frame(maxWidth: .infinity, alignment: .topLeading)
        }
    }
}
