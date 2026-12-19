import AppKit
import Foundation

/// What went wrong and what to do, as the server words it (docs/interfaces/20261031-http_api.md#errors):
/// what happened, what the person can do, the buttons that take them there, and the tool's own words
/// for the details. The app lays it out and does what its buttons say. Only what the server cannot
/// say (it is not reachable) is worded here.
// @project-doc docs/architecture/20261031-frontend.md#errors
struct Problem: Equatable, Identifiable {
    /// Who can make it right: the person, time, Janus itself, or not known.
    enum Owner: String { case user, wait, janus, unknown }

    /// Where it came from: the server's words, the service not reached, a request of the app's
    /// own to the internet that got no answer, or anything else the app met.
    enum Kind { case served, unreachable, network, local }

    /// A place in the app a button opens (`Place` in `backend/crates/janus-base/src/problem/mod.rs`).
    enum Place: String, CaseIterable {
        case general, permissions, steward, agents, library, phoneAccess, stewardSources, stewardWiki
    }

    /// Where a button takes the person, or what it does.
    enum Target: Equatable {
        /// A place in the app, `item` what to show there.
        case open(place: Place, item: String?)
        /// Do again what failed, as the place it is shown knows how.
        case retry
        /// Continue the run from where it stopped.
        case resume
        case link(URL)

        init?(_ j: JSON) {
            switch j["kind"].str {
            case "open": guard let place = Place(rawValue: j["place"].str) else { return nil }; self = .open(place: place, item: j["item"].string)
            case "retry": self = .retry
            case "resume": self = .resume
            case "link": guard let url = URL(string: j["url"].str) else { return nil }; self = .link(url)
            default: return nil
            }
        }

        var json: JSON {
            switch self {
            case .open(let place, let item): ["kind": "open", "place": JSON(place.rawValue), "item": JSON(item)]
            case .retry: ["kind": "retry"]
            case .resume: ["kind": "resume"]
            case .link(let url): ["kind": "link", "url": JSON(url.absoluteString)]
            }
        }
    }

    struct Action: Equatable, Identifiable {
        let label: String
        let target: Target
        var id: String { label }
    }

    var id = UUID()
    var kind: Kind = .local
    var title: String
    var fix: String = ""
    var actions: [Action] = []
    var owner: Owner = .unknown
    var detail: String = ""
    /// What failed, as the place it is shown says it (「保存记忆失败」, 「没存上」), above the title.
    var context: String?
    /// Whose logs go with it when it is reported, as the server named them; handed back as is.
    var logs: JSON = .null

    init(title: String, fix: String = "", actions: [Action] = [], owner: Owner = .unknown, detail: String = "", kind: Kind = .local) {
        self.kind = kind
        self.title = title
        self.fix = fix
        self.actions = actions
        self.owner = owner
        self.detail = detail
    }

    /// A problem as the server sends it; nil for anything else (`null`, an older string field).
    init?(_ j: JSON) {
        guard let title = j["title"].string else { return nil }
        kind = .served
        self.title = title
        fix = j["fix"].str
        actions = j["actions"].array.compactMap { a in Target(a["to"]).map { Action(label: a["label"].str, target: $0) } }
        owner = Owner(rawValue: j["owner"].str) ?? .unknown
        detail = j["detail"].str
        context = j["context"].string
        logs = j["logs"]
    }

    static func == (a: Problem, b: Problem) -> Bool {
        (a.kind, a.title, a.fix, a.owner, a.detail) == (b.kind, b.title, b.fix, b.owner, b.detail)
            && (a.actions, a.context, a.logs) == (b.actions, b.context, b.logs)
    }

    /// The same problem under `context` (what failed, as the place says it).
    func within(_ context: String) -> Problem {
        var p = self
        p.context = context
        return p
    }

    /// The title and what to do, as one line, for where only text goes.
    var line: String { fix.isEmpty ? title : "\(title)：\(fix)" }

    /// The problem in the server's shape, with the place's `context`: what the end-to-end state
    /// shows, and read back whole by `init?(JSON)`.
    var json: JSON {
        ["title": JSON(title), "fix": JSON(fix), "owner": JSON(owner.rawValue), "detail": JSON(detail),
         "context": JSON(context), "logs": logs,
         "actions": .array(actions.map { ["label": JSON($0.label), "to": $0.target.json] })]
    }

    /// Whether there is anything to read past the title and the fix.
    var hasDetail: Bool { !detail.isEmpty && detail != title }

    /// The problem of any error the app met: the server's own when it sent one; when the service could
    /// not be reached, that; else the error's words as the title.
    static func of(_ error: Error) -> Problem {
        if let api = error as? APIError {
            if let p = api.problem { return p }
            if api.status == 0 { return unreachable(api.message) }
            return Problem(title: api.message, fix: L.text("看不明白原因的话，把详细信息反馈给我们。"), detail: api.message)
        }
        if let url = error as? URLError { return network(url) }
        let text = error.localizedDescription
        return Problem(title: text, fix: L.text("看不明白原因的话，把详细信息反馈给我们。"), detail: text)
    }

    /// The app could not reach its own service.
    static func unreachable(_ raw: String) -> Problem {
        Problem(title: L.text("连不上 Janus 服务"),
                fix: L.text("服务可能正在重启，几秒后再试。一直这样的话，退出 Janus 再打开。"),
                owner: .wait, detail: raw, kind: .unreachable)
    }

    /// A request from the app to the internet (an update, a page) that got no answer.
    static func network(_ e: URLError) -> Problem {
        let fix = switch e.code {
        case .notConnectedToInternet, .networkConnectionLost, .dataNotAllowed:
            L.text("这台 Mac 没有连上网络。连上之后再试。")
        case .timedOut:
            L.text("网络太慢或对方繁忙，稍后再试。")
        case .serverCertificateUntrusted, .serverCertificateHasBadDate, .serverCertificateNotYetValid, .secureConnectionFailed:
            L.text("证书没有通过校验，常见于公司网络或代理在检查 HTTPS 流量。换一个网络试试。")
        case .cannotFindHost, .dnsLookupFailed:
            L.text("找不到服务器的地址。检查网络；用代理或 VPN 的话，确认它在运行。")
        default:
            L.text("检查网络和代理后再试。")
        }
        return Problem(title: L.text("网络请求没有成功"), fix: fix, owner: .user, detail: e.localizedDescription, kind: .network)
    }

    /// What 「反馈这个问题」 writes in the issue, above the version and the logs.
    var report: String {
        var lines = [context.map { "\($0)：\(title)" } ?? title]
        if !fix.isEmpty { lines.append(fix) }
        if hasDetail { lines.append(""); lines.append(L.text("详细信息：")); lines.append(detail) }
        return lines.joined(separator: "\n")
    }

    /// Everything shown, as text to copy.
    var copied: String {
        [context, title, fix, hasDetail ? detail : nil].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: "\n")
    }
}

/// A failed request: its status, the server's `Problem` when it sent one, and the words to show
/// where only text goes (`{"error": Problem, "message": "..."}`, docs/interfaces/20261031-http_api.md#errors).
struct APIError: LocalizedError {
    let status: Int
    let message: String
    var problem: Problem?
    var errorDescription: String? { message }

    init(status: Int, message: String, problem: Problem? = nil) {
        self.status = status
        self.message = message
        self.problem = problem
    }

    /// A refusal as the server sent it: the JSON error, or the body as text from anything else.
    init(status: Int, body: Data) {
        let parsed = try? JSON.parse(body)
        let problem = parsed.flatMap { Problem($0["error"]) }
        let text = String(decoding: body, as: UTF8.self)
        self.init(status: status, message: parsed?["message"].string ?? (text.isEmpty ? "HTTP \(status)" : text), problem: problem)
    }
}

extension AppStore {
    /// Shows what went wrong: a card at the top right that stays until it is closed, with what to do,
    /// its buttons, the details and a way to report it. `context` says what failed above the server's
    /// words (「保存记忆失败」); `retry` is what its 「重试」 does. The newest three stay.
    func fail(_ error: Error, context: String? = nil, retry: (@MainActor () async -> Void)? = nil) {
        // The service gone is said once, by `ServiceLost`, not by every request that met it.
        if let api = error as? APIError, api.status == 0, serviceLostAt != nil { return }
        var p = Problem.of(error)
        p.context = context
        fail(p, retry: retry)
    }

    func fail(_ problem: Problem, retry: (@MainActor () async -> Void)? = nil) {
        // The same problem again (a retry that failed the same way) replaces the one shown.
        problems.removeAll { $0 == problem }
        problems.append(problem)
        if let retry { problemRetries[problem.id] = retry }
        while problems.count > Self.problemsShown { dismissProblem(problems[0].id) }
        if !Snapshots.active { AccessibilityNotification.Announcement(problem.title).post() }
    }

    static let problemsShown = 3

    func dismissProblem(_ id: UUID) {
        problems.removeAll { $0.id == id }
        problemRetries[id] = nil
    }

    /// Does what a problem's button says. `retry` and `resume` are the place's own: a card shown
    /// with no retry has none.
    func perform(_ action: Problem.Action, of problem: Problem, retry: (@MainActor () async -> Void)? = nil) async {
        switch action.target {
        case .open(let place, let item): open(place: place, item: item)
        case .retry, .resume:
            let again = retry ?? problemRetries[problem.id]
            dismissProblem(problem.id)
            await again?()
        case .link(let url): if !Snapshots.active { NSWorkspace.shared.open(url) }
        }
    }

    /// Whether a button of `problem` can be done here: a retry only where there is one to do.
    func can(_ action: Problem.Action, of problem: Problem, retry: (@MainActor () async -> Void)?) -> Bool {
        switch action.target {
        case .retry, .resume: retry != nil || problemRetries[problem.id] != nil
        default: true
        }
    }

    /// A place a problem's button opens.
    func open(place: Problem.Place, item: String?) {
        switch place {
        case .general: openSettings(.general)
        case .permissions: openSettings(.permissions)
        case .steward: openSettings(.steward)
        case .agents:
            if let item, !item.isEmpty { editAgent(.existing(item)) } else { openSettings(.agents) }
        case .library: openSettings(.library)
        case .phoneAccess: openSettings(.phoneAccess)
        case .stewardSources:
            showingSettings = false
            open(.steward)
            showStewardBackstage(.sources)
        case .stewardWiki:
            showingSettings = false
            open(.steward)
            showStewardBackstage(.wiki)
        }
    }
}
