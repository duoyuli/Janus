import Foundation

/// The demonstration's commands (docs/operations/20261206-e2e_tests.md#tour), for the scenario that
/// plays it and for `just tour`, which records it:
///
///     tour (start it, as 「观看演示」) | tour-next (「下一步」) | tour-click (the click the step asks
///     for, done on its page) | tour-end [setup] (退出演示, or 「开始配置」)
///     tour-mark <frame> | tour-seal | tour-save <path> <follow-up> <run> (recording)
extension Snapshots {
    static func tour(_ command: String, _ arg: String, store: AppStore) async {
        switch command {
        case "tour": store.startTour()
        case "tour-next": store.tour?.next()
        case "tour-end": store.endTour(setUp: arg == "setup")
        case "tour-click": await click(store.tour)
        // A frame begins with everything the pages read read afresh, the open run too.
        case "tour-mark":
            store.api.recorder?.mark(arg)
            await store.loadMeta()
            await store.loadSetup()
            await store.loadRuns()
            await store.loadLoops()
            await store.inbox.refresh(store)
            await store.loadSteward()
            await store.run?.read()
        case "tour-seal": store.api.recorder?.seal()
        case "tour-save":
            let p = arg.split(separator: " ").map(String.init)
            guard p.count == 3, let tape = store.api.recorder?.tape(followUp: p[1], run: p[2]) else { return }
            try? tape.data().write(to: URL(fileURLWithPath: p[0]))
        default: break
        }
    }

    /// The click the step asks for, as the person makes it on the page: 「派给」 then 「派出」, the
    /// question's first option then 「提交」, 「验收」, or the run's row in the inbox.
    private static func click(_ tour: Tour?) async {
        guard let tour, let action = tour.step.action, let stage = tour.store.tourStage else { return }
        let s = tour.store
        switch action {
        case .sendFollowUp:
            guard let row = s.steward?["followUps"]["open"].array.first(where: { $0["id"].str == stage.followUp }) else { return }
            s.prepareFollowUpSend(row, to: .team(id: row["team"]["id"].str, name: row["team"]["name"].str))
            await s.confirmFollowUpSend()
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
    static func tourState(_ store: AppStore) -> JSON {
        guard let t = store.tour else { return ["on": false] }
        let target = t.step.target
        return [
            "on": true, "step": JSON(t.step.id.rawValue), "at": JSON(t.at), "steps": JSON(t.steps.count),
            "title": JSON(t.step.title), "text": JSON(t.step.text),
            "screen": JSON(String(describing: t.store.screen)),
            "target": target.map { JSON(String(describing: $0)) } ?? .null,
            "spot": JSON(t.store.tourStage?.hole(target) != nil),
            // Where it is in the window.
            "spotRect": t.store.tourStage?.hole(target).map { r in JSON("\(Int(r.minX)),\(Int(r.minY)) \(Int(r.width))x\(Int(r.height))") } ?? .null,
            "problems": JSON.array(t.store.problems.map(\.json)),
        ]
    }
}
