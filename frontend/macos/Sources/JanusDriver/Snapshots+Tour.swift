import Foundation
import JanusBase
import JanusShell

/// The demonstration's commands (docs/operations/20261206-e2e_tests.md#tour), for the scenario that
/// plays it and for `just tour`, which records it:
///
///     tour (start it, as 「观看演示」) | tour-next (「下一步」) | tour-click (the click the step asks
///     for, done on its page) | tour-end [setup] (退出演示, or 「开始配置」)
///     tour-mark <frame> | tour-seal | tour-save <path> <follow-up> <run> (recording)
extension Snapshots {
    func tour(_ command: String, _ arg: String, stores: AppStores) async {
        let store = stores.root
        let steward = stores.steward
        let chats = stores.chats
        let loops = stores.loops
        let memory = stores.memory
        let library = stores.library
        let hostEnv = stores.hostEnv
        let agents = stores.agents
        let teams = stores.teams
        switch command {
        case "tour": stores.startTour()
        case "tour-next": stores.tour?.next()
        case "tour-end": stores.endTour(setUp: arg == "setup")
        case "tour-click": await click(stores.tour)
        // A frame begins with everything the pages read read afresh, the open run too.
        case "tour-mark":
            recorder.mark(arg)
            await store.loadMeta()
            await store.loadSetup()
            await store.loadRuns()
            await loops.loadLoops()
            await store.inbox.refresh(store)
            await steward.loadSteward()
            await store.run?.read()
        case "tour-seal": recorder.seal()
        case "tour-save":
            let p = arg.split(separator: " ").map(String.init)
            guard p.count == 3 else { return }
            try? recorder.tape(followUp: p[1], run: p[2]).data().write(to: URL(fileURLWithPath: p[0]))
        default: break
        }
    }

    /// The click the step asks for, as the person makes it on the page: 「派给」 then 「派出」, the
    /// question's first option then 「提交」, 「验收」, or the run's row in the inbox.
    private func click(_ tour: Tour?) async {
        guard let tour, let action = tour.step.action, let stage = tour.stores.root.tourStage else { return }
        let s = tour.stores.root
        switch action {
        case .sendFollowUp:
            let steward = tour.stores.steward
            guard let row = steward.view?["followUps"]["open"].array.first(where: { $0["id"].str == stage.followUp }) else { return }
            steward.prepareFollowUpSend(row, to: .team(id: row["team"]["id"].str, name: row["team"]["name"].str))
            await steward.confirmFollowUpSend()
        case .openRun:
            s.open(.run(stage.run))
        case .actOnRun:
            guard let run = s.run else { return }
            if tour.step.id == .accept {
                await run.act(.accept)
            } else if let card = run.state.cards.first(where: { $0.kind == .decision || $0.kind == .question }) {
                run.picks[card.key] = card.options.first
                await run.answer(card)
            }
        }
    }

    /// The demonstration as the window shows it: the step, its page, and whether what it points at
    /// is on screen.
    func tourState(_ stores: AppStores) -> JSON {
        guard let t = stores.tour else { return ["on": false] }
        let target = t.step.target
        return [
            "on": true, "step": JSON(t.step.id.rawValue), "at": JSON(t.at), "steps": JSON(t.steps.count),
            "title": JSON(t.step.title), "text": JSON(t.step.text),
            "screen": JSON(t.stores.root.screen?.driverName),
            "target": target.map { JSON(String(describing: $0)) } ?? .null,
            "spot": JSON(t.stores.root.tourStage?.hole(target) != nil),
            // Where it is in the window.
            "spotRect": t.stores.root.tourStage?.hole(target).map { r in JSON("\(Int(r.minX)),\(Int(r.minY)) \(Int(r.width))x\(Int(r.height))") } ?? .null,
            "problems": JSON.array(t.stores.root.problems.map(\.json)),
        ]
    }
}
