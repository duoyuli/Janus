import Foundation
import JanusBase
import JanusState
import JanusWire
import Observation

/// The demonstration (docs/architecture/20261217-macos_onboarding.md#tour): its own stores on the
/// recording, the step shown, and the person's clicks that move it on. The person's own stores,
/// server and data are not touched; leaving ends it.
// @project-doc docs/architecture/20261217-macos_onboarding.md#tour
@Observable @MainActor
package final class Tour {
    package let stores: AppStores
    /// The person's own stores, which leaving goes back to.
    weak var owner: AppStores?
    package let steps: [TourStep]
    package private(set) var at = 0
    private let replay: TourReplay

    package var step: TourStep { steps[at] }
    /// The steps of the step's chapter, and its place among them.
    var place: (n: Int, of: Int)? {
        guard let c = step.chapter else { return nil }
        let inChapter = steps.filter { $0.chapter == c }
        return ((inChapter.firstIndex { $0.id == step.id } ?? 0) + 1, inChapter.count)
    }

    /// The demonstration of `tape`, on stores `assemble` builds on the recording.
    init(tape: TourTape, assemble: AppStores.Assemble) {
        let replay = TourReplay(tape)
        self.replay = replay
        let stores = assemble(API(replay: replay), nil)
        stores.root.tourStage = TourStage(tape)
        self.stores = stores
        steps = TourStep.all
        replay.onWrite { [weak self] method, path, body in self?.wrote(method, path, body) }
    }

    /// The recording of the app's language, or else of the other one.
    static func make(assemble: AppStores.Assemble) -> Tour? {
        guard let tape = TourTape.bundled(L.serverLanguage) ?? TourTape.bundled(L.serverLanguage == "en" ? "zh" : "en") else { return nil }
        return Tour(tape: tape, assemble: assemble)
    }

    func start() async {
        await stores.bootTour()
        await arrive()
    }

    package func next() {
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
        stores.close()
    }

    /// The person moved the page to where the step wanted: the run opened from the inbox.
    func screenChanged() {
        if step.action == .openRun, stores.root.screen == .run(stores.root.tourStage?.run ?? "") { next() }
    }

    /// What the person did that would have written to the server; the step's own click moves on.
    private func wrote(_ method: String, _ path: String, _ body: JSON) {
        guard method == "POST", let run = stores.root.tourStage?.run else { return }
        switch step.action {
        case .sendFollowUp where path.contains("/follow-ups/") && path.hasSuffix("/send"):
            next()
        case .answerRun where path == "/api/runs/\(run)/actions":
            next()
        default: break
        }
    }

    /// Show the step: its frame of the recording, and its page as the step needs it.
    private func arrive() async {
        let s = step
        let store = stores.root
        guard let stage = store.tourStage else { return }
        if let frame = replay.tape.frame(s.frame) { replay.go(to: frame) }
        switch s.id {
        case .welcome, .sidebar:
            store.stewardTab = .today
            store.present(.steward)
        case .followUp, .send:
            store.stewardTab = .followUps
            store.present(.steward)
        case .plan, .work, .ask, .delivery:
            if store.screen != .run(stage.run) { store.present(.run(stage.run)) }
            guard let run = store.run else { return }
            // Whoever critiques the work, beside the conversation; otherwise the conversation alone, which
            // ends with what waits on the person (the question, the delivery's card).
            // In this frame others are done and the critique is at work; in the one before nothing is done.
            if s.id == .work, let working = await until({
                let subtasks = run.shown.orderedSubtasks
                return subtasks.contains { $0.status == .succeeded } ? subtasks.first { $0.status == .running } : nil
            }) {
                run.panel = .subtask(working.id)
            } else {
                run.panel = nil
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
            if Task.isCancelled { return nil }
        }
        return nil
    }
}
