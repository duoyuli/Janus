import AppKit
import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// A hot path of the interface, at a few sizes of what it is given.
struct Case {
    let name: String
    /// What a size counts.
    let of: String
    let sizes: [Int]
    /// Gets ready, and gives the work to be counted: the same each time it is done.
    let make: @MainActor (Int) -> () -> Void
}

@MainActor let cases = [
    Case(name: "view.decode", of: "turns", sizes: [25, 100, 400]) { n in
        let data = Sample.view(turns: n).data()
        return { _ = Served.Record(try! JSON.parse(data)) }
    },
    Case(name: "markdown.parse", of: "replies", sizes: [1, 4, 16]) { n in
        let text = Sample.replies(n)
        return { _ = MDDoc.parse(text) }
    },
    Case(name: "markdown.layout", of: "replies", sizes: [1, 4, 16]) { n in
        let stage = Stage()
        var from = 0
        return {
            // Never the same words again: the app keeps what it has parsed.
            from += n
            stage.show(MarkdownText(text: Sample.replies(n, from: from)).id(from))
        }
    },
    Case(name: "markdown.stream", of: "replies before it", sizes: [1, 4, 16]) { n in
        let stage = Stage(), before = Sample.replies(n).count
        var round = 0
        return {
            // Twenty frames of a reply being written.
            round += 1
            let text = Sample.replies(n + 1, from: round * 100)
            for k in 0...20 { stage.show(StreamingMarkdown(text: String(text.prefix(before + k * 12)))) }
        }
    },
    // The least a list costs: rows with nothing in them.
    Case(name: "list.floor", of: "rows", sizes: [1000, 4000]) { n in
        Stage(ScrollView { LazyVStack(spacing: 0) { ForEach(0..<n, id: \.self) { _ in Color.clear.frame(height: 20) } } }).scrolling()
    },
    Case(name: "diff.scroll", of: "lines", sizes: [200, 1000, 4000]) { n in
        let st = Served.Record(["outputs": [["name": "改动", "path": "/w/a.diff", "kind": "run_changes"]]])
        let run = RecordModel(id: "bench", owner: .run, store: App.store)
        App.service.diff = Sample.diff(lines: n)
        return Stage(DiffReviewView(run: run, review: DiffReview(run: run, output: st.outputs[0])) { EmptyView() }.inApp(), width: 480).scrolling()
    },
    Case(name: "chat.open", of: "turns", sizes: [5, 20, 60]) { n in
        let stage = Stage(), chat = chat(turns: n)
        var turn = 0
        return {
            turn += 1
            stage.show(chat.id(turn))
            stage.settle()
        }
    },
    Case(name: "chat.scroll", of: "turns", sizes: [5, 20, 60]) { n in Stage(chat(turns: n)).scrolling() },
]

@MainActor private func chat(turns: Int) -> some View {
    let st = Served.Record(Sample.view(turns: turns)), lead = SessionTarget.member("lead")
    return SessionCard(run: RecordModel(id: "bench", owner: .solo, store: App.store), st: st, title: "", info: st.session(lead), target: lead, place: .reading).inApp()
}

extension View {
    /// As the app's windows have it.
    @MainActor fileprivate func inApp() -> some View { janusLook().appEnvironment(App.store.services) }
}
