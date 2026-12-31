import Foundation
@testable import JanusBase
@testable import JanusDriver
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// A page an agent publishes opens in the browser by itself, unless the person has it in front of
/// them: there it goes on to the new version.
@MainActor
struct PublishedPageTests {
    @Test func onlyAPageThatIsNotShownOpensByItself() async {
        let s = AppStores.forTests(API(replay: Pages(shown: "seen"))).root
        await s.openPublished(run: "r", owner: .run, artifact: "seen")
        #expect(opened(s) == [])
        await s.openPublished(run: "r", owner: .run, artifact: "new")
        #expect(opened(s) == ["/artifact/run/r/new/2/key/"])
        #expect(s.problems.isEmpty)
    }

    /// Asked for, it opens wherever else it is.
    @Test func theCardAlwaysOpensIt() async {
        let s = AppStores.forTests(API(replay: Pages(shown: "seen"))).root
        await s.openArtifact(run: "r", owner: .run, artifact: "seen")
        #expect(opened(s) == ["/artifact/run/r/seen/2/key/"])
    }

    private func opened(_ s: AppStore) -> [String] {
        (s.services.effects as! DriverEffects).opened.map { $0.absoluteString.replacingOccurrences(of: s.api.base.absoluteString, with: "") }
    }
}

/// Says where each page is, and that the one named `shown` is in front of the person.
private final class Pages: ServedReplay, Sendable {
    private let shown: String

    init(shown: String) { self.shown = shown }

    func answer(_ path: String) -> JSON {
        let artifact = path.split(separator: "/").dropLast().last.map(String.init) ?? ""
        return ["path": .string("/artifact/run/r/\(artifact)/2/key/"), "shown": .bool(artifact == shown)]
    }

    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
