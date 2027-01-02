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
]
