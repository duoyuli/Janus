import JanusDesign
import SwiftUI

@MainActor let markdownCases = [
    Case(name: "markdown.parse", of: "replies", sizes: [1, 4, 16], shown: false) { n in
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
    // The least those words cost: each line by itself, in the system's own font.
    Case(name: "markdown.floor", of: "replies", sizes: [1, 4, 16]) { n in
        let stage = Stage()
        var from = 0
        return {
            from += n
            let lines = Sample.replies(n, from: from).split(separator: "\n").map(String.init)
            stage.show(VStack(alignment: .leading) { ForEach(lines.indices, id: \.self) { Text(lines[$0]) } }.id(from))
        }
    },
    Case(name: "markdown.stream", of: "replies before it", sizes: [1, 4, 16]) { n in
        let stage = Stage(), before = Sample.replies(n) + "\n\n"
        var round = 0
        return {
            // Twenty frames of a reply being written, what is before it staying as it is.
            round += 1
            let text = Sample.reply(n + round)
            for k in 1...20 { stage.show(ScrollView { StreamingMarkdown(text: before + text.prefix(k * 20)) }) }
        }
    },
]
