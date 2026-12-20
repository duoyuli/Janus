import JanusBase
import SwiftUI

/// What problems are laid out against: the ones shown, whether the service is gone, and doing what
/// their buttons say (`AppStore` in the app).
@MainActor
package protocol ProblemHost: AnyObject {
    /// The problems shown at the top right, oldest first.
    var problems: [Problem] { get }
    /// Since when the service has not answered; nil while it does.
    var serviceLostAt: Date? { get }
    /// Whether a button of `problem` can be done here: a retry only where there is one to do.
    func can(_ action: Problem.Action, of problem: Problem, retry: (@MainActor () async -> Void)?) -> Bool
    /// Does what a problem's button says.
    func perform(_ action: Problem.Action, of problem: Problem, retry: (@MainActor () async -> Void)?) async
    func reportProblem(_ problem: Problem) async
    func dismissProblem(_ id: UUID)
    /// A notice of something done (「已复制」).
    func show(_ msg: String)
}

/// What went wrong, laid out the same wherever it shows (a card at the top right, under a run, on an
/// account's card, a whole page): what happened, what to do, the buttons that do it, and the details
/// with copying and reporting them. Only the server's words, never the app's guesses.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#errors
package struct ProblemView: View {
    let problem: Problem
    var store: any ProblemHost
    /// What 「重试」 does here; nil where there is none.
    var retry: (@MainActor () async -> Void)?
    /// The place it is shown in (`problem::Place`): a button to it is left out.
    var here: Problem.Place?
    package init(problem: Problem, store: any ProblemHost, retry: (@MainActor () async -> Void)? = nil, here: Problem.Place? = nil) {
        self.problem = problem
        self.store = store
        self.retry = retry
        self.here = here
    }
    @Local private var showingDetail = false
    @Environment(\.copy) private var copy

    private var tone: Tone { problem.owner == .wait ? .amber : .red }
    private var icon: String {
        switch problem.owner {
        case .wait: "clock.fill"
        case .user: "exclamationmark.triangle.fill"
        case .janus, .unknown: "xmark.octagon.fill"
        }
    }
    /// The server's buttons this place can do, and 「重试」 where the place can try again and the
    /// server named no way to.
    private var buttons: [Problem.Action] {
        var shown = problem.actions.filter { a in
            if case .open(let place, _) = a.target, place == here { return false }
            return store.can(a, of: problem, retry: retry)
        }
        let again = shown.contains { $0.target == .retry || $0.target == .resume }
        let retryHere = Problem.Action(label: L.text("重试"), target: .retry)
        if !again, store.can(retryHere, of: problem, retry: retry) { shown.append(retryHere) }
        return shown
    }
    /// A fault not the person's: reporting it is offered beside the buttons, not only in the details.
    private var reportable: Bool { problem.owner == .janus || problem.owner == .unknown }

    package var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let context = problem.context {
                Text(context).font(.caption).foregroundStyle(.secondary)
            }
            HStack(alignment: .firstTextBaseline, spacing: 7) {
                Image(systemName: icon).foregroundStyle(tone.color).accessibilityHidden(true)
                Text(problem.title).font(.callout.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true).selectable()
            }
            if !problem.fix.isEmpty {
                Text(problem.fix).font(.callout).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true).selectable()
                    .padding(.leading, 22)
            }
            if !buttons.isEmpty || reportable || problem.hasDetail {
                HStack(spacing: 8) {
                    ForEach(Array(buttons.enumerated()), id: \.offset) { i, a in
                        let act = { Task { await store.perform(a, of: problem, retry: retry) } }
                        Button(a.label) { act() }
                            .buttonStyle(BorderedProminentButtonStyle(), when: i == 0)
                            .controlSize(.small)
                            .probedButton(a.label, id: problem.id, action: { _ = act() })
                    }
                    if reportable && !problem.hasDetail {
                        Button(L.text("反馈这个问题")) { Task { await store.reportProblem(problem) } }.controlSize(.small)
                    }
                    Spacer(minLength: 0)
                    if problem.hasDetail {
                        Button(showingDetail ? L.text("收起详细信息") : L.text("详细信息")) { showingDetail.toggle() }
                            .buttonStyle(.link).font(.caption)
                    }
                }
                .padding(.leading, 22)
            }
            if showingDetail {
                VStack(alignment: .leading, spacing: 6) {
                    ScrollView {
                        Text(problem.detail).font(.system(.caption, design: .monospaced))
                            .selectable().frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(maxHeight: 140)
                    HStack(spacing: 8) {
                        Button(L.text("复制")) { copy(problem.copied); store.show(L.text("已复制")) }
                        Button(L.text("反馈这个问题")) { Task { await store.reportProblem(problem) } }
                    }
                    .controlSize(.small)
                }
                .padding(8)
                .background(Color.primary.opacity(0.05), in: RoundedRectangle(cornerRadius: Radius.control))
                .padding(.leading, 22)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
    }
}

extension View {
    /// `style` when `on`, else the default.
    @ViewBuilder func buttonStyle<S: PrimitiveButtonStyle>(_ style: S, when on: Bool) -> some View {
        if on { buttonStyle(style) } else { self }
    }
}

/// A problem in a place of its own (under a run, on a card): `ProblemView` on its tone's quiet ground.
package struct ProblemNote: View {
    let problem: Problem
    var store: any ProblemHost
    var here: Problem.Place?
    var retry: (@MainActor () async -> Void)?
    package init(problem: Problem, store: any ProblemHost, here: Problem.Place? = nil, retry: (@MainActor () async -> Void)? = nil) {
        self.problem = problem
        self.store = store
        self.here = here
        self.retry = retry
    }

    package var body: some View {
        let color = (problem.owner == .wait ? Tone.amber : Tone.red).color
        ProblemView(problem: problem, store: store, retry: retry, here: here)
            .padding(10)
            .background(color.opacity(0.08), in: RoundedRectangle(cornerRadius: Radius.control))
    }
}

/// A page that could not be shown (a document, a diff, a run): the problem in the middle of where
/// the page would be, with 「重试」 when the page can read again.
package struct ProblemPage: View {
    let problem: Problem
    var store: any ProblemHost
    var retry: (@MainActor () async -> Void)?
    package init(problem: Problem, store: any ProblemHost, retry: (@MainActor () async -> Void)? = nil) {
        self.problem = problem
        self.store = store
        self.retry = retry
    }

    package var body: some View {
        ProblemView(problem: problem, store: store, retry: retry)
            .frame(maxWidth: 460)
            .padding(24)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// The problems shown at the top right, newest at the bottom: each stays until it is closed, as the
/// person needs time to read what to do. A notice of something done (`Toast`) sits above them.
package struct ProblemStack: View {
    var store: any ProblemHost
    package init(store: any ProblemHost) {
        self.store = store
    }

    package var body: some View {
        VStack(alignment: .trailing, spacing: 8) {
            if let since = store.serviceLostAt { ServiceLost(store: store, since: since) }
            ForEach(store.problems) { p in
                ProblemCard(problem: p, store: store)
            }
        }
    }
}

/// One problem as a card of the system material, closed with its ×.
struct ProblemCard: View {
    let problem: Problem
    var store: any ProblemHost

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.panel)
        HStack(alignment: .top, spacing: 6) {
            ProblemView(problem: problem, store: store)
            Button { store.dismissProblem(problem.id) } label: {
                Image(systemName: "xmark").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            }
            .buttonStyle(.plain)
            .help(L.text("关闭"))
            .accessibilityLabel(L.text("关闭"))
        }
        .padding(.horizontal, 14).padding(.vertical, 12)
        .frame(width: 380, alignment: .leading)
        .background(.regularMaterial, in: shape)
        .overlay(shape.strokeBorder((problem.owner == .wait ? Tone.amber : Tone.red).color.opacity(0.45)))
        .shadow(color: .black.opacity(0.14), radius: 10, y: 3)
    }
}

/// The app lost its service: said once it has been gone longer than a restart takes, with where to
/// look once it has been gone a while. It goes away by itself when the service is back.
struct ServiceLost: View {
    var store: any ProblemHost
    let since: Date
    /// A restart (an update, `just dev`) is back within this.
    static let quiet: TimeInterval = 5
    /// Gone this long, it is not a restart: the log says why.
    static let long: TimeInterval = 30
    @Environment(\.openURL) private var openURL

    var body: some View {
        TimelineView(.periodic(from: since, by: 1)) { ctx in
            let gone = ctx.date.timeIntervalSince(since)
            if gone >= Self.quiet {
                let shape = RoundedRectangle(cornerRadius: Radius.panel)
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        ProgressView().controlSize(.small)
                        Text(L.text("和 Janus 服务的连接断了，正在重新连接…")).font(.callout.weight(.semibold))
                    }
                    Text(gone >= Self.long
                         ? L.text("一直连不上的话，退出 Janus 再打开；服务的日志里有原因。")
                         : L.text("服务重启时会这样，一般几秒就好，正在做的事不会丢。"))
                        .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    if gone >= Self.long {
                        Button(L.text("打开日志")) {
                            openURL(JanusHome.current(ProcessInfo.processInfo.environment).serviceLog)
                        }
                        .controlSize(.small)
                    }
                }
                .padding(.horizontal, 14).padding(.vertical, 12)
                .frame(width: 380, alignment: .leading)
                .background(.regularMaterial, in: shape)
                .overlay(shape.strokeBorder(Tone.amber.color.opacity(0.45)))
                .shadow(color: .black.opacity(0.14), radius: 10, y: 3)
                .accessibilityElement(children: .combine)
            }
        }
    }
}
