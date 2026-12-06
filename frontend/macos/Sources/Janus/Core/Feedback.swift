import AppKit
import Foundation

/// Feedback from the app: what the person writes becomes a new issue on Janus's GitHub repository,
/// filled in on GitHub's new-issue page in the browser, where they submit it with their own GitHub
/// account. The app holds no GitHub credential and sends nothing itself.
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

    /// GitHub's new-issue page with the title and body filled in. When that link would be too long,
    /// the body stays out of it and comes back as `clipboard`, for the person to paste.
    static func link(repo: String, title: String, body: String) -> (url: URL, clipboard: String?) {
        let full = page(repo, title: title, body: body)
        if full.absoluteString.count <= maxLink { return (full, nil) }
        return (page(repo, title: title, body: L.text("正文太长，放进了剪贴板：粘贴到这里")), body)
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
    /// Opens GitHub's new-issue page with what the person wrote, puts an over-long body on the
    /// clipboard, and clears what was written. An app a test drives keeps the link instead of opening it.
    func sendFeedback(_ text: String, withInfo: Bool) {
        let body = Feedback.body(text, info: withInfo ? Feedback.info(version: Updater.shared.current) : nil)
        let (url, clipboard) = Feedback.link(repo: Feedback.repo, title: Feedback.title(text), body: body)
        feedbackLink = url
        feedbackText = ""
        if !Snapshots.active {
            if let clipboard { copyText(clipboard) }
            NSWorkspace.shared.open(url)
        }
        show(clipboard == nil ? L.text("已在浏览器打开 GitHub，点提交就好") : L.text("已在浏览器打开 GitHub，正文在剪贴板里"))
    }
}
