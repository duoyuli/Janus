import SwiftUI
import Testing
@testable import JanusBase
@testable import JanusDesign

/// Someone has the color the server names, and is grey while it names none the app knows.
@Test @MainActor func aPersonHasTheColorTheServerNames() {
    func hue(_ json: JSON) -> Hue { Person(json).hue }
    #expect(hue(["id": "zhang-yiming", "name": "张一鸣", "hue": "violet", "avatar": "abc"]) == .violet)
    #expect(hue(["id": "codex", "name": "Codex", "hue": "grey", "agentKind": "codex"]) == .grey)
    #expect(hue(["id": "a", "name": "A"]) == .grey)
    #expect(hue(["id": "a", "name": "A", "hue": "teal"]) == .grey)
    for hue in Hue.allCases {
        #expect(Hue.allCases.filter { $0.color == hue.color } == [hue], "each has a color of its own")
    }
}
