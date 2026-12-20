import AppKit
import SwiftUI

extension AppStore: ProblemHost {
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
