import AppKit
import Foundation

/// Feedback from the app: what the person writes, or a problem they report with its logs, becomes a
/// new issue on Janus's GitHub repository, filled in on GitHub's new-issue page in the browser, where
/// they read it and submit it with their own GitHub account. The app holds no GitHub credential and
/// sends nothing itself.
// @project-doc docs/architecture/20261031-frontend.md#feedback
enum Feedback {
    /// Where issues go: the update source when the build has one, else the project's own repository.
    @MainActor static var repo: String { Updater.shared.repo ?? "duoyuli/Janus" }
    /// GitHub turns away links much longer than this; past it the text goes on the clipboard.
    static let maxLink = 8000
    /// The issue's title: the first line written, cut short.
    static let titleLength = 80

    /// What 「附上版本和系统信息」 adds, one line: the app's version, macOS and the interface language.
    static func info(version: String, system: OperatingSystemVersion = ProcessInfo.processInfo.operatingSystemVersion,
                     language: String = L.serverLanguage) -> String {
        "Janus \(version) · macOS \(system.majorVersion).\(system.minorVersion).\(system.patchVersion) · \(language)"
    }

    static func title(_ text: String) -> String {
        let first = text.split(whereSeparator: \.isNewline).lazy.map { $0.trimmingCharacters(in: .whitespaces) }.first { !$0.isEmpty } ?? ""
        return first.count > titleLength ? String(first.prefix(titleLength - 1)) + "…" : first
    }

    static func body(_ text: String, info: String?) -> String {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let info else { return text }
        return "\(text)\n\n---\n\(info)"
    }

    /// GitHub's new-issue page with the title and body filled in, and `logs` (a reported problem's,
    /// as the service wrote them) below the body. What does not fit the link comes back as
    /// `clipboard`, for the person to paste: the logs alone when the body fits without them, else
    /// all of it.
    static func link(repo: String, title: String, body: String, logs: String = "") -> (url: URL, clipboard: String?) {
        let whole = logs.isEmpty ? body : "\(body)\n\n\(logs)"
        let full = page(repo, title: title, body: whole)
        if full.absoluteString.count <= maxLink { return (full, nil) }
        if !logs.isEmpty {
            let without = page(repo, title: title, body: "\(body)\n\n\(L.text("日志放进了剪贴板：粘贴到这里"))")
            if without.absoluteString.count <= maxLink { return (without, logs) }
        }
        return (page(repo, title: title, body: L.text("正文太长，放进了剪贴板：粘贴到这里")), whole)
    }

    /// Opens the new-issue page `link` makes and puts what did not fit on the clipboard; an app a
    /// test drives opens nothing. What to tell the person comes back.
    @MainActor static func open(title: String, body: String, logs: String = "") -> (url: URL, clipboard: String?, said: String) {
        let (url, clipboard) = link(repo: repo, title: title, body: body, logs: logs)
        if !Snapshots.active {
            if let clipboard { copyText(clipboard) }
            NSWorkspace.shared.open(url)
        }
        let said = switch clipboard {
        case nil: L.text("已在浏览器打开 GitHub，点提交就好")
        case logs: L.text("已在浏览器打开 GitHub，日志在剪贴板里，粘贴进正文再提交")
        default: L.text("已在浏览器打开 GitHub，正文在剪贴板里")
        }
        return (url, clipboard, said)
    }

    private static func page(_ repo: String, title: String, body: String) -> URL {
        URL(string: "https://github.com/\(repo)/issues/new?title=\(escape(title))&body=\(escape(body))")!
    }

    /// Everything but unreserved characters escaped: a `+` or `&` the person wrote stays theirs.
    private static func escape(_ s: String) -> String {
        s.addingPercentEncoding(withAllowedCharacters: CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")) ?? ""
    }
}

extension AppStore {
    /// Opens GitHub's new-issue page with what the person wrote, and clears what was written.
    func sendFeedback(_ text: String, withInfo: Bool) {
        let body = Feedback.body(text, info: withInfo ? Feedback.info(version: Updater.shared.current) : nil)
        opened(Feedback.open(title: Feedback.title(text), body: body))
        feedbackText = ""
    }

    /// 「反馈这个问题」: GitHub's new-issue page filled in with the problem, the app's version and
    /// the logs the service picks for it (`POST /api/feedback/logs`), read there before submitting.
    /// Without the service it goes without the logs.
    func reportProblem(_ problem: Problem) async {
        let logs = (try? await api.post("/api/feedback/logs", ["of": problem.logs]))?["text"].str ?? ""
        let body = Feedback.body(problem.report, info: Feedback.info(version: Updater.shared.current))
        opened(Feedback.open(title: Feedback.title(problem.report), body: body, logs: logs))
    }

    private func opened(_ issue: (url: URL, clipboard: String?, said: String)) {
        feedbackLink = issue.url
        feedbackClipboard = issue.clipboard
        show(issue.said)
    }
}
