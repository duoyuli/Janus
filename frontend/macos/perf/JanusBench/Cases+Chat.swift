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
]

@MainActor private func chat(turns: Int) -> some View {
    let st = Served.Record(Sample.view(turns: turns)), lead = SessionTarget.member("lead")
    return SessionCard(run: RecordModel(id: "bench", owner: .solo, store: App.store), st: st, title: "", info: st.session(lead), target: lead, place: .reading).inApp()
}
