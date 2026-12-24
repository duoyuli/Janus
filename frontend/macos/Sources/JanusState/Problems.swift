import Foundation
import JanusBase
import JanusDesign

extension AppStore: ProblemHost {
    /// Shows what went wrong, with what to do, its buttons, the details and a way to report it, until
    /// it is closed: in the sheet over the window if one is open, else as a card at the top right.
    /// `context` says what failed above the server's words (「保存记忆失败」); `retry` is what its
    /// 「重试」 does. `key` names the read that failed, for one done again on the server's news: it
    /// goes once that read works, and closed, the same failure does not come back before that. The
    /// newest three stay.
    // @project-doc docs/architecture/20261206-macos_ui_conventions.md#errors
    package func fail(_ error: Error, context: String? = nil, reading key: AnyHashable? = nil, retry: (@MainActor () async -> Void)? = nil) {
        // The service gone is said once, by `ServiceLost`, not by every read that met it. What the
        // person asked for is answered where they asked it.
        if key != nil, let api = error as? APIError, api.status == 0, serviceLostAt != nil { return }
        var p = Problem.of(error)
        p.context = context
        fail(p, reading: key, retry: retry)
    }

    package func fail(_ problem: Problem, reading key: AnyHashable? = nil, retry: (@MainActor () async -> Void)? = nil) {
        if let key, closedReads[key] == problem { return }
        // The same problem again leaves the one shown as it is: made anew under the pointer, its ×
        // would miss the click.
        if let shown = problems.first(where: { $0 == problem }) {
            raised[shown.id] = Raised(retry: retry, read: key, sheet: cover)
            if key == nil { services.effects.announce(problem.title) }
            return
        }
        // What this read, or the last thing done in this sheet, said before is past.
        for (id, r) in raised where key == nil ? (r.read == nil && r.sheet != nil && r.sheet == cover) : r.read == key { drop(id) }
        problems.append(problem)
        raised[problem.id] = Raised(retry: retry, read: key, sheet: cover)
        while problems.count > Self.problemsShown { drop(problems[0].id) }
        services.effects.announce(problem.title)
    }

    static let problemsShown = 3

    /// The sheet over the window, which hides what the window shows at its top right: none of it
    /// could be read or closed there.
    private var cover: String? { sheet?.id ?? (permissions.reviewPresented ? "review" : nil) }
    package var covered: Bool { cover != nil }
    /// What went wrong since the sheet over the window opened, shown in it.
    package var sheetProblems: [Problem] { problems.filter { p in cover != nil && raised[p.id]?.sheet == cover } }

    /// The sheet of `id` closed: what was done in it and failed goes with it; a read that failed
    /// meanwhile shows in the window.
    func sheetLeft(_ id: String) {
        for (problem, r) in raised where r.sheet == id {
            if r.read == nil { drop(problem) } else { raised[problem]?.sheet = nil }
        }
    }

    /// The sheet's work goes on: what it said went wrong before is past.
    package func clearSheetProblems() {
        for p in sheetProblems where raised[p.id]?.read == nil { drop(p.id) }
    }

    /// The read `key` worked: what it said went wrong is past.
    package func readWorked(_ key: AnyHashable) {
        closedReads[key] = nil
        for (id, r) in raised where r.read == key { drop(id) }
    }

    /// The person closed a problem.
    package func dismissProblem(_ id: UUID) {
        if let key = raised[id]?.read { closedReads[key] = problems.first { $0.id == id } }
        drop(id)
    }

    func drop(_ id: UUID) {
        problems.removeAll { $0.id == id }
        raised[id] = nil
    }

    /// Since when the service has been gone, while that is to be said.
    package var serviceLostShown: Date? { serviceLostClosed ? nil : serviceLostAt }
    package func closeServiceLost() { serviceLostClosed = true }
    package func hideToast() { toast = nil }

    /// Does what a problem's button says. `retry` and `resume` are the place's own: a card shown
    /// with no retry has none.
    package func perform(_ action: Problem.Action, of problem: Problem, retry: (@MainActor () async -> Void)? = nil) async {
        switch action.target {
        case .open(let place, let item):
            // The place is under the sheet: what is written in it goes only if the person says so.
            if sheet != nil {
                guard confirmDiscard() else { return }
                closeSheet()
            }
            // Gone where it is put right: what was in the way is looked at anew when asked again.
            if [.preset, .project, .loops].contains(place) { drop(problem.id) }
            open(place: place, item: item)
        case .retry, .resume:
            let again = retry ?? raised[problem.id]?.retry
            drop(problem.id)
            await again?()
        case .link(let url): services.effects.open(url)
        }
    }

    /// Whether a button of `problem` can be done here: a retry only where there is one to do.
    package func can(_ action: Problem.Action, of problem: Problem, retry: (@MainActor () async -> Void)?) -> Bool {
        switch action.target {
        case .retry, .resume: retry != nil || raised[problem.id]?.retry != nil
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
        case .stewardSources:
            showingSettings = false
            open(.steward)
            stewardTab = .sources
        case .stewardWiki:
            showingSettings = false
            open(.steward)
            stewardTab = .wiki
        case .preset: if let preset = preset(item ?? "") { show(.preset(PresetDraft(preset))) }
        case .project: if let project = project(item ?? "") { show(.project(project)) }
        case .loops: open(.loops(item ?? ""))
        }
    }
}

/// Where a problem shown came from.
struct Raised {
    /// What its 「重试」 does.
    var retry: (@MainActor () async -> Void)?
    /// The read that failed; nil for something the person did.
    var read: AnyHashable?
    /// The sheet that was over the window, by its id.
    var sheet: String?
}
