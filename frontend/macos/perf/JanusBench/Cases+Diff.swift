import JanusBase
import JanusSession
import JanusState
import JanusWire
import SwiftUI

@MainActor let diffCases = [
    Case(name: "diff.scroll", of: "lines", sizes: [200, 4000]) { n in
        let st = Served.Record(["outputs": [["name": "改动", "path": "/w/a.diff", "kind": "run_changes"]]])
        let run = RecordModel(id: "bench", owner: .run, store: App.store)
        App.service.diff = Sample.diff(lines: n)
        return Stage(measuredDiff(run: run, output: st.outputs[0]).inApp(), width: 480).scrolling()
    },
]
