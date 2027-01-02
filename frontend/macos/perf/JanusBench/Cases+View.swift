import JanusBase
import JanusWire

@MainActor let viewCases = [
    Case(name: "view.decode", of: "turns", sizes: [25, 100, 400], shown: false) { n in
        let data = Sample.view(turns: n).data()
        return { _ = Served.Record(try! JSON.parse(data)) }
    },
]
