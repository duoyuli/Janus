import Foundation
@testable import JanusShell
@testable import JanusState
import Testing

/// The box to write in folds as 通用 is left, unless it holds words that were not sent; sending folds it.
@MainActor @Test func theFeedbackBoxStaysOpenOverWordsNotSent() {
    let s = AppStores.forTests().root
    s.writeFeedback()
    s.feedbackText = " \n"
    s.leaveFeedback()
    #expect(!s.feedbackOpen && !s.feedbackTyping)
    s.writeFeedback()
    s.feedbackText = "打不开"
    s.leaveFeedback()
    #expect(s.feedbackOpen && !s.feedbackTyping, "there when the page comes back, without taking the caret")
    s.sendFeedback(s.feedbackText)
    #expect(!s.feedbackOpen && s.feedbackText.isEmpty)
}

private func query(_ url: URL) -> [String: String] {
    Dictionary(uniqueKeysWithValues: (URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? []).map { ($0.name, $0.value ?? "") })
}

/// The title is the first line written, cut short; the body is all of it, with the info line under a rule.
@Test func feedbackTitleIsTheFirstLine() {
    #expect(Feedback.title("\n  打不开任务页  \n点了没反应") == "打不开任务页")
    let long = String(repeating: "长", count: 100)
    #expect(Feedback.title(long).count == Feedback.titleLength)
    #expect(Feedback.title(long).hasSuffix("…"))
    #expect(Feedback.body(" 点了没反应 \n", info: "Janus 1 · macOS 15.0.0 · zh") == "点了没反应\n\n---\nJanus 1 · macOS 15.0.0 · zh")
    #expect(Feedback.info(version: "2026.12.04", system: OperatingSystemVersion(majorVersion: 15, minorVersion: 2, patchVersion: 1), language: "en")
            == "Janus 2026.12.04 · macOS 15.2.1 · en")
}

/// The link is GitHub's new-issue page of the repository, and what the person wrote comes back
/// unchanged: a `+`, `&` or `#` stays theirs.
@Test func feedbackLinkCarriesTheTextAsWritten() {
    let body = "a+b & c#d = 100%\n第二行"
    let (url, clipboard) = Feedback.link(repo: "o/r", title: "a+b & c", body: body)
    #expect(clipboard == nil)
    #expect(url.absoluteString.hasPrefix("https://github.com/o/r/issues/new?"))
    #expect(query(url) == ["title": "a+b & c", "body": body])
}

/// A body too long for a link goes on the clipboard; the link keeps the title and says where the text is.
@Test func feedbackTooLongForALinkGoesOnTheClipboard() {
    let body = String(repeating: "很长的反馈。", count: 600)
    let (url, clipboard) = Feedback.link(repo: "o/r", title: "长", body: body)
    #expect(clipboard == body)
    #expect(url.absoluteString.count <= Feedback.maxLink)
    #expect(query(url)["title"] == "长")
    #expect(query(url)["body"] != body)
}

/// A reported problem's logs go below the body; when they make the link too long, they alone go
/// on the clipboard and the link keeps the body and says where to paste them.
@Test func feedbackLogsGoOnTheClipboardWhenTheyDoNotFit() {
    let body = "改时区失败：没有这个时区\n\n---\nJanus 1 · macOS 15.0.0 · zh"
    let short = "<details><summary>日志</summary>\n\nok\n\n</details>"
    let (url, clipboard) = Feedback.link(repo: "o/r", title: "改时区失败", body: body, logs: short)
    #expect(clipboard == nil)
    #expect(query(url)["body"] == "\(body)\n\n\(short)")

    let long = String(repeating: "2026-12-10T02:43:45Z 一行很长的日志\n", count: 400)
    let (cut, pasted) = Feedback.link(repo: "o/r", title: "改时区失败", body: body, logs: long)
    #expect(pasted == long)
    #expect(cut.absoluteString.count <= Feedback.maxLink)
    #expect(query(cut)["body"]?.hasPrefix(body) == true)
    #expect(query(cut)["body"] != "\(body)\n\n\(long)")
}
