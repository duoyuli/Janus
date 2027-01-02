import JanusSession
import JanusState
import JanusWire
import SwiftUI

@MainActor let chatCases = [
    Case(name: "chat.open", of: "turns", sizes: [5, 60]) { n in
        let stage = Stage(), chat = chat(turns: n)
        var turn = 0
        return {
            turn += 1
            stage.show(chat.id(turn))
            stage.settle()
        }
    },
    Case(name: "chat.scroll", of: "turns", sizes: [5, 60]) { n in Stage(chat(turns: n)).scrolling() },
    Case(name: "chat.stream", of: "replies before it", sizes: [0, 4, 16]) { n in
        let run = RecordModel(id: "bench", owner: .solo, store: App.store), before = Sample.replies(n) + "\n\n"
        let stage = Stage(chat(turns: 20, in: run))
        var round = 0
        return {
            // Twenty frames of a reply being written, at the end of a conversation.
            round += 1
            let text = Sample.reply(n + round)
            for k in 1...20 {
                run.preview["member:lead"] = LivePreview(["text": .string(before + text.prefix(k * 20))])
                stage.frame()
            }
        }
    },
    Case(name: "chat.update", of: "turns", sizes: [5, 60]) { n in
        // The view comes again after an event, all but the same as before.
        let run = RecordModel(id: "bench", owner: .solo, store: App.store), views = (0..<2).map { Served.Record(Sample.view(turns: n, seq: $0)) }
        let stage = Stage(chat(views[0], in: run))
        var round = 0
        return {
            round += 1
            stage.show(chat(views[round % 2], in: run))
        }
    },
]

@MainActor private func chat(turns: Int, in run: RecordModel? = nil) -> some View { chat(Served.Record(Sample.view(turns: turns)), in: run) }

@MainActor private func chat(_ st: Served.Record, in run: RecordModel?) -> some View {
    let lead = SessionTarget.member("lead")
    return SessionCard(run: run ?? RecordModel(id: "bench", owner: .solo, store: App.store), st: st, title: "", info: st.session(lead), target: lead, place: .reading).inApp()
}
