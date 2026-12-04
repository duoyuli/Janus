import SwiftUI

/// 反馈: a line or a few about a problem or a wish, sent on as a GitHub issue (`Feedback`).
// @project-doc docs/architecture/20261031-frontend.md#feedback
struct FeedbackSheet: View {
    let store: AppStore
    @Local private var text = ""
    @AppStorage("janus.feedbackInfo", store: .janus) private var withInfo = true

    private var empty: Bool { text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        SheetLayout(title: L.text("反馈"), subtitle: L.text("写下问题或想法，在 GitHub 上提交成一个 issue")) {
            VStack(alignment: .leading, spacing: 16) {
                FormField(L.text("想说什么"), hint: L.text("第一行做标题")) {
                    TextArea(text: $text, placeholder: L.text("遇到了什么问题，或者想要什么"), minHeight: 160)
                }
                VStack(alignment: .leading, spacing: 4) {
                    Toggle(L.text("附上版本和系统信息"), isOn: $withInfo)
                    Text(verbatim: Feedback.info(version: Updater.shared.current))
                        .font(.caption).foregroundStyle(.secondary).padding(.leading, 20)
                }
            }
        } footer: {
            SheetActions(primary: L.text("去 GitHub 提交"), dirty: !empty, disabled: empty,
                         help: empty ? L.text("先写点什么") : L.text("在浏览器打开 GitHub 的新建 issue 页，内容已填好，登录后点提交")) {
                store.sendFeedback(text, withInfo: withInfo)
            }
        }
        .frame(minWidth: 520, idealWidth: 560, minHeight: 380, idealHeight: 420)
    }
}
