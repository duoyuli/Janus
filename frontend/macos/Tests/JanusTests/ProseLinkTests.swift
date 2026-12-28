import Foundation
@testable import JanusDesign
@testable import JanusSession
@testable import JanusShell
@testable import JanusState
import Testing

/// Where the links in agent prose lead: a path is read from the folder the agent works in.
struct ProseLinkTests {
    private let folder = URL(fileURLWithPath: "/work/books", isDirectory: true)

    private func leads(_ text: String) -> [String] {
        let whole = MDInline.text(text, base: folder, font: .text), line = MD.inline(text, in: folder)
        let links = [whole, line].map { $0.runs.compactMap { $0.link?.absoluteURL } }
        #expect(links[0].map(\.standardizedFileURL.path) == links[1].map(\.standardizedFileURL.path), "a line leads where the whole text does")
        return links[0].map { $0.isFileURL ? $0.standardizedFileURL.path : $0.absoluteString }
    }

    @Test func aPathIsSeenFromTheFolder() {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        #expect(leads("写在 [报告](docs/a.md) 里") == ["/work/books/docs/a.md"])
        #expect(leads("[a](./%E6%8A%A5%20%E5%91%8A.md) [b](/abs/b.pdf) [c](~/Downloads/c.pdf)") == ["/work/books/报 告.md", "/abs/b.pdf", home + "/Downloads/c.pdf"])
        #expect(leads("[w](https://example.com/a)") == ["https://example.com/a"])
    }

    @Test func theLineAfterAFileIsNoPartOfItsName() {
        #expect(MDLink.file("/a.swift:12", exists: { _ in false }) == "/a.swift")
        #expect(MDLink.file("/a.swift:12:3", exists: { _ in false }) == "/a.swift")
        #expect(MDLink.file("/a:12", exists: { _ in true }) == "/a:12", "a file named so")
        #expect(MDLink.file("/a.swift", exists: { _ in false }) == "/a.swift")
    }

    @Test @MainActor func aFileThatIsGoneIsSaid() {
        let store = AppStores.forTests().root
        _ = DocLinks.handle(URL(fileURLWithPath: "/nowhere/图.png"), store: store)
        #expect(store.toast?.contains("图.png") == true)
    }
}
