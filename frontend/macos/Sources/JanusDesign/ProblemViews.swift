import JanusBase
import SwiftUI

/// What the app tells the person over what they are doing: what went wrong, a notice of something
/// done, the service gone; and doing what a problem's buttons say (`AppStore` in the app).
@MainActor
package protocol ProblemHost: AnyObject {
    /// What went wrong, oldest first.
    var problems: [Problem] { get }
    /// What went wrong since the sheet over the window opened.
    var sheetProblems: [Problem] { get }
    /// A sheet is over the window: it shows what there is to tell (`SheetLayout`), as nothing
    /// behind it can be read or closed.
    var covered: Bool { get }
    /// The notice of something done, while it shows.
    var toast: String? { get }
    func hideToast()
    /// What it says was done can be taken back.
    var toastUndoes: Bool { get }
    func undoToast() async
    /// Since when the service has not answered; nil while it does, and once the person closed it.
    var serviceLostShown: Date? { get }
    func closeServiceLost()
    /// Whether a button of `problem` can be done here: a retry only where there is one to do.
    func can(_ action: Problem.Action, of problem: Problem, retry: (@MainActor () async -> Void)?) -> Bool
    /// Does what a problem's button says.
    func perform(_ action: Problem.Action, of problem: Problem, retry: (@MainActor () async -> Void)?) async
    func reportProblem(_ problem: Problem) async
    func dismissProblem(_ id: UUID)
    /// A notice of something done (「已复制」).
    func show(_ msg: String, undo: (@MainActor () async -> Void)?)
}

extension ProblemHost {
    package func show(_ msg: String) { show(msg, undo: nil) }
}

/// What went wrong, laid out the same wherever it shows (a card at the top right, a sheet, under a run, on an
/// account's card, a whole page): what happened, what to do, the buttons that do it, and the details
/// with copying and reporting them. Only the server's words, never the app's guesses.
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
                Text(context).font(.fine).foregroundStyle(.secondary)
            }
            HStack(alignment: .firstTextBaseline, spacing: 7) {
                Image(systemName: icon).foregroundStyle(tone.color).accessibilityHidden(true)
                Text(problem.title).font(.note.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true).selectable()
            }
            if !problem.fix.isEmpty {
                Text(problem.fix).font(.note).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true).selectable()
                    .padding(.leading, 22)
            }
            if !buttons.isEmpty || reportable || problem.hasDetail {
                HStack(spacing: 8) {
                    ForEach(Array(buttons.enumerated()), id: \.offset) { i, a in
                        let act = { Task { await store.perform(a, of: problem, retry: retry) } }
                        Button(a.label) { act() }
                            .buttonStyle(i == 0 ? .primary : .fill)
                            .controlSize(.small)
                            .probedButton(a.label, id: problem.id, action: { _ = act() })
                    }
                    if reportable && !problem.hasDetail {
                        Button(L.text("反馈这个问题")) { Task { await store.reportProblem(problem) } }.controlSize(.small)
                    }
                    Spacer(minLength: 0)
                    if problem.hasDetail {
                        Button(showingDetail ? L.text("收起详细信息") : L.text("详细信息")) { showingDetail.toggle() }
                            .buttonStyle(.textLink).font(.fine)
                    }
                }
                .padding(.leading, 22)
            }
            if showingDetail {
                VStack(alignment: .leading, spacing: 6) {
                    ScrollView {
                        Text(problem.detail).font(.mono)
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
                .background(Color.ink.opacity(0.05), in: RoundedRectangle(cornerRadius: Radius.control))
                .padding(.leading, 22)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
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

/// What the window tells at its top right, above the settings too: the notice of something done,
/// which goes by itself, then what stays until it is closed (`NoticeCards`). While a sheet covers the
/// window it shows them itself (`SheetLayout`).
package struct WindowNotices: View {
    var store: any ProblemHost
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    package init(store: any ProblemHost) {
        self.store = store
    }

    package var body: some View {
        let coming: AnyTransition = reduceMotion ? .opacity : .move(edge: .trailing).combined(with: .opacity)
        VStack(alignment: .trailing, spacing: 8) {
            if !store.covered {
                if let t = store.toast {
                    Toast(text: t, store: store).transition(coming)
                }
                NoticeCards(store: store, problems: store.problems).frame(width: 380).transition(coming)
            }
        }
        .animation(Motion.quick(reduceMotion), value: store.toast)
        .animation(Motion.quick(reduceMotion), value: store.problems)
    }
}

/// What stays until it is closed: the service gone, then `problems`, newest at the bottom, each a
/// card as wide as there is room for. What does not fit in height scrolls, so that every × can be
/// reached.
struct NoticeCards: View {
    var store: any ProblemHost
    let problems: [Problem]
    /// How tall the cards are, and how much of that there is room for.
    @Local private var tall: CGFloat = 0
    @Local private var room: CGFloat = 0

    var body: some View {
        if store.serviceLostShown != nil || !problems.isEmpty {
            ScrollView {
                VStack(spacing: 8) {
                    if let since = store.serviceLostShown { ServiceLost(store: store, since: since) }
                    ForEach(problems) { p in
                        NoticeCard(color: (p.owner == .wait ? Tone.amber : Tone.red).color, close: { store.dismissProblem(p.id) }) {
                            ProblemView(problem: p, store: store)
                        }
                    }
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { tall = $0 }
            }
            .scrollBounceBehavior(.basedOnSize)
            // The cards' shadows, while all of them fit.
            .scrollClipDisabled(tall <= room)
            // No taller than the cards: what is beside them stays in reach.
            .frame(maxHeight: tall)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { room = $0 }
        }
    }
}

private struct NoticeHostKey: EnvironmentKey {
    static let defaultValue: (any ProblemHost)? = nil
}

extension EnvironmentValues {
    /// Whose notices a sheet shows while it is over the window; nil outside the app's own sheets.
    package var noticeHost: (any ProblemHost)? {
        get { self[NoticeHostKey.self] }
        set { self[NoticeHostKey.self] = newValue }
    }
}

/// The one frame of what stays until it is closed: `content` on a card of the system material, with
/// a × of a full button's size at its top right.
struct NoticeCard<Content: View>: View {
    let color: Color
    let close: () -> Void
    @ViewBuilder var content: Content

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.pane)
        HStack(alignment: .top, spacing: 6) {
            content.frame(maxWidth: .infinity, alignment: .leading)
            // Up into the padding, so that the glyph stays level with the title.
            CloseNotice(action: close).padding(.top, -4).padding(.trailing, -6)
        }
        .padding(.horizontal, 14).padding(.vertical, 12)
        .background(.regularMaterial, in: shape)
        .overlay(shape.strokeBorder(color.opacity(0.45)))
        .overOthers()
        .shadow(color: .black.opacity(0.14), radius: 10, y: 3)
    }
}

/// The × that closes what the app tells: a button of 24 points, not the glyph alone.
struct CloseNotice: View {
    let action: () -> Void
    @Local private var id = UUID()

    var body: some View {
        IconButton(symbol: "xmark", label: L.text("关闭"), action: action)
            .probedButton(L.text("关闭"), id: id, action: action)
    }
}

/// The app lost its service: said once it has been gone longer than a restart takes, with where to
/// look once it has been gone a while. It goes away by itself when the service is back, or for this
/// time when it is closed.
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
                NoticeCard(color: .you, close: { store.closeServiceLost() }) {
                    VStack(alignment: .leading, spacing: 6) {
                        VStack(alignment: .leading, spacing: 6) {
                            HStack(spacing: 8) {
                                ProgressView().controlSize(.small)
                                Text(L.text("和 Janus 服务的连接断了，正在重新连接…")).font(.note.weight(.semibold))
                            }
                            Text(gone >= Self.long
                                 ? L.text("一直连不上的话，退出 Janus 再打开；服务的日志里有原因。")
                                 : L.text("服务重启时会这样，一般几秒就好，正在做的事不会丢。"))
                                .font(.note).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        }
                        .accessibilityElement(children: .combine)
                        if gone >= Self.long {
                            Button(L.text("打开日志")) {
                                openURL(JanusHome.current(ProcessInfo.processInfo.environment).serviceLog)
                            }
                            .controlSize(.small)
                        }
                    }
                }
            }
        }
    }
}
