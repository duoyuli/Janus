import Foundation
import JanusBase
import JanusWire
import Observation

/// The three chapters of the demonstration, in the order the work goes: what the person said, the
/// team doing it, the person deciding.
enum TourChapter: Int, CaseIterable {
    case steward = 1, team, inbox

    var title: String {
        switch self {
        case .steward: L.text("管家记下你说的事")
        case .team: L.text("团队把它做完")
        case .inbox: L.text("你在收件箱里拍板")
        }
    }
}

/// What a step points at on the page; the view showing it marks itself (`tourSpot`).
enum TourTarget: Hashable {
    case sidebar, followUp, followUpSend, subtasks, session, question, inboxEntry, accept
}

/// What the person does on the page to move a step on: the click the step asks for. A step without
/// one moves on with 「下一步」.
enum TourAction: Equatable {
    /// 「派出」 in the follow-up's sheet.
    case sendFollowUp
    /// An answer to the run's question, or its acceptance: an action on the run.
    case actOnRun
    /// The run opened from the inbox.
    case openRun
}

enum TourStepID: String, CaseIterable {
    case welcome, sidebar, followUp, send, plan, work, ask, inbox, open, accept, end
}

/// One step: the frame of the recording it shows, what it points at, what it says, and the click it
/// waits for.
struct TourStep: Equatable {
    let id: TourStepID
    let chapter: TourChapter?
    let frame: String
    let target: TourTarget?
    let action: TourAction?
    let title: String
    let text: String

    /// The steps, in order: a welcome, three chapters of three steps, each with one click of the
    /// person's own, and the end.
    static func all(team: String) -> [TourStep] {
        [
            TourStep(id: .welcome, chapter: nil, frame: "start", target: nil, action: nil,
                     title: L.text("两分钟看懂 Janus"),
                     text: L.text("用一份演示数据走一遍：你随口答应的一件事，怎样变成一支 Agent 团队交回来、经过验收的结果。演示不连模型、不花 token，也不碰你的任何东西，随时可以退出。")),
            TourStep(id: .sidebar, chapter: .steward, frame: "start", target: .sidebar, action: nil,
                     title: L.text("Janus 有三块"),
                     text: L.text("管家是只为你工作的助理；团队是一支分工协作的 Agent 团队；对话是你和一个 Agent 一对一。最上面的收件箱汇总所有等你处理的事。")),
            TourStep(id: .followUp, chapter: .steward, frame: "start", target: .followUp, action: nil,
                     title: L.text("管家记得你答应过什么"),
                     text: L.text("你在 Claude Code 里答应过别人一件事。管家读到了，记成一条跟进，到期会提醒你，还看出这件事该交给哪个团队。")),
            TourStep(id: .send, chapter: .steward, frame: "start", target: .followUpSend, action: .sendFollowUp,
                     title: L.text("一键交给团队"),
                     text: L.text("管家已经把它写成了目标。点「派给 \(team)」，看一眼目标，再点「派出」。")),
            TourStep(id: .plan, chapter: .team, frame: "planned", target: .subtasks, action: nil,
                     title: L.text("负责人拆解目标"),
                     text: L.text("团队的负责人接下目标，拆成子任务，每个都写明验收标准，再派给合适的数字员工。")),
            TourStep(id: .work, chapter: .team, frame: "working", target: .session, action: nil,
                     title: L.text("数字员工各自动手"),
                     text: L.text("每名数字员工的计划、思考和每一处改动都看得见。写代码的不给自己打分：另一名数字员工独立验证。")),
            TourStep(id: .ask, chapter: .team, frame: "asking", target: .question, action: .actOnRun,
                     title: L.text("只有该你拍板的事才来找你"),
                     text: L.text("负责人能定的自己定，遇到只有你能回答的才问你。选一个选项，点「提交」。")),
            TourStep(id: .inbox, chapter: .inbox, frame: "delivered", target: .inboxEntry, action: nil,
                     title: L.text("等你的事都在收件箱"),
                     text: L.text("所有团队要你审批的、回答的、交付了等你验收的，都汇总在这里。手机上也能看。")),
            TourStep(id: .open, chapter: .inbox, frame: "delivered", target: .inboxEntry, action: .openRun,
                     title: L.text("任务交付了"),
                     text: L.text("刚才那个目标做完了，等你验收。点开它。")),
            TourStep(id: .accept, chapter: .inbox, frame: "delivered", target: .accept, action: .actOnRun,
                     title: L.text("每条验收标准都有证据"),
                     text: L.text("交付卡片里，每条验收标准都附上了证据：跑过的测试、改过的文件。看过了点「验收」，任务就完成了；不满意就让负责人改。")),
            TourStep(id: .end, chapter: nil, frame: "accepted", target: nil, action: nil,
                     title: L.text("这就是 Janus 的一圈"),
                     text: L.text("管家记下你说的事，团队把它做完并拿出证据，你在收件箱里拍板。想自己动手时，在「对话」里和一个 Agent 一对一。接下来配好你自己的 Agent，就能开始。")),
        ]
    }
}

/// What the demonstration's pages need to know: the ids its steps point at, and the views that
/// mark themselves as a step's target, for the overlay to find on screen.
/// Observed: the layers move their hole as soon as a target lays out, scrolls or comes in later
/// (a question shows once its frame is read).
@Observable @MainActor
final class TourStage {
    @ObservationIgnored let followUp: String
    @ObservationIgnored let run: String
    /// The demonstration these pages show, for the layers over them (`TourLayer`).
    @ObservationIgnored weak var tour: Tour?
    /// Where each target is on screen, in the window (SwiftUI's global space), as its view tells it.
    private var spots: [TourTarget: (rect: CGRect, by: UUID)] = [:]

    init(_ tape: TourTape) {
        followUp = tape.followUp
        run = tape.run
    }

    /// View `by` is at `rect`, or (nil) is gone or out of sight; one view's going does not take
    /// another's place.
    func place(_ target: TourTarget, _ rect: CGRect?, by view: UUID) {
        if let rect, !rect.isNull, rect.width >= 1, rect.height >= 1 {
            spots[target] = (rect, view)
        } else if spots[target]?.by == view {
            spots[target] = nil
        }
    }

    /// Where `target` is on screen, a little larger; nil while it is not.
    func hole(_ target: TourTarget?) -> CGRect? {
        target.flatMap { spots[$0] }?.rect.insetBy(dx: -6, dy: -6)
    }
}

/// The demonstration (docs/architecture/20261217-macos_onboarding.md#tour): its own store on the
/// recording, the step shown, and the person's clicks that move it on. The person's own store,
/// server and data are not touched; leaving ends it.
// @project-doc docs/architecture/20261217-macos_onboarding.md#tour
@Observable @MainActor
final class Tour {
    let store: AppStore
    /// The person's own store, which leaving goes back to.
    weak var owner: AppStore?
    let steps: [TourStep]
    private(set) var at = 0
    private let replay: TourReplay

    var step: TourStep { steps[at] }
    /// The steps of the step's chapter, and its place among them.
    var place: (n: Int, of: Int)? {
        guard let c = step.chapter else { return nil }
        let inChapter = steps.filter { $0.chapter == c }
        return ((inChapter.firstIndex { $0.id == step.id } ?? 0) + 1, inChapter.count)
    }

    init(tape: TourTape, services: AppServices) {
        let replay = TourReplay(tape)
        self.replay = replay
        let store = AppStore(api: API(replay: replay), services: services)
        let stage = TourStage(tape)
        store.tourStage = stage
        self.store = store
        steps = TourStep.all(team: tape.team)
        stage.tour = self
        replay.onWrite { [weak self] method, path, body in self?.wrote(method, path, body) }
    }

    /// The recording of the app's language, or else of the other one.
    static func make(services: AppServices) -> Tour? {
        guard let tape = TourTape.bundled(L.serverLanguage) ?? TourTape.bundled(L.serverLanguage == "en" ? "zh" : "en") else { return nil }
        return Tour(tape: tape, services: services)
    }

    func start() async {
        await store.bootTour()
        await arrive()
    }

    func next() {
        guard at + 1 < steps.count else { return }
        at += 1
        Task { await arrive() }
    }

    /// Back to the first step, the recording at its start.
    func restart() {
        at = 0
        Task { await arrive() }
    }

    func close() {
        replay.close()
        store.close()
    }

    /// The person moved the page to where the step wanted: the run opened from the inbox.
    func screenChanged() {
        if step.action == .openRun, store.screen == .run(store.tourStage?.run ?? "") { next() }
    }

    /// What the person did that would have written to the server; the step's own click moves on.
    private func wrote(_ method: String, _ path: String, _ body: JSON) {
        guard method == "POST", let run = store.tourStage?.run else { return }
        switch step.action {
        case .sendFollowUp where path.contains("/follow-ups/") && path.hasSuffix("/send"):
            next()
        case .actOnRun where path == "/api/runs/\(run)/actions":
            next()
        default: break
        }
    }

    /// Show the step: its frame of the recording, and its page as the step needs it.
    private func arrive() async {
        let s = step
        guard let stage = store.tourStage else { return }
        if let frame = replay.tape.frame(s.frame) { replay.go(to: frame) }
        switch s.id {
        case .welcome, .sidebar:
            store.stewardPage = .conversation
            store.present(.steward)
        case .followUp, .send:
            store.stewardPage = .followUps
            store.present(.steward)
        case .plan, .work, .ask, .accept:
            if store.screen != .run(stage.run) { store.present(.run(stage.run)) }
            guard let run = store.run else { return }
            run.page = .workbench
            run.inspector = .subtasks
            run.inspectorShown = true
            // The verifier at work; otherwise the conversation with the lead, which ends with what
            // waits on the person (the question above the composer, the delivery's card).
            if s.id == .work, let working = await until({ run.shown.orderedSubtasks.last }) {
                run.showSession(working.id)
            } else {
                run.showSession(nil)
            }
        case .inbox, .open, .end:
            store.present(.inbox)
        }
    }

    /// `value` once the page has read the frame (a moment), or nil after a few seconds.
    private func until<T>(_ value: () -> T?) async -> T? {
        for _ in 0..<60 {
            if let v = value() { return v }
            try? await Task.sleep(nanoseconds: 50_000_000)
        }
        return nil
    }
}

extension AppStore {
    /// The demonstration's store reads what its pages show from the recording: no guide, no
    /// landing page of its own, nothing told to the system.
    func bootTour() async {
        async let m: Void = loadMeta()
        async let r: Void = loadRuns()
        _ = await (m, r)
        await loadSetup()
        await inbox.refresh(self)
        await loadSteward()
        followEvents()
    }

    /// Show the demonstration over the window, on its own store; the person's pages stay as they
    /// are underneath. False when this app has no recording to play.
    @discardableResult
    func startTour() -> Bool {
        guard tour == nil else { return true }
        guard let t = Tour.make(services: services) else {
            show(L.text("这个版本没有带演示"))
            return false
        }
        showingSettings = false
        if guideShown { sheet = nil }
        t.owner = self
        tour = t
        Task { await t.start() }
        return true
    }

    /// Leave the demonstration; `setUp` goes on to the guide's way of setting Janus up.
    func endTour(setUp: Bool = false) {
        tour?.close()
        tour = nil
        if setUp { show(.guide) }
    }
}
