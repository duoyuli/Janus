import JanusSession
import SwiftUI

/// A Markdown file read in its own window.
@MainActor let documentCases = [
    Case(name: "document.scroll", of: "replies", sizes: [10, 40]) { n in
        Stage(measuredDocument(App.store, Sample.replies(n)).inApp(), width: 800).scrolling()
    },
    Case(name: "document.open", of: "replies", sizes: [10, 40]) { n in
        let stage = Stage(width: 800)
        var round = 0
        return {
            round += 1
            stage.show(measuredDocument(App.store, Sample.replies(n, from: round)).inApp().id(round))
        }
    },
]
