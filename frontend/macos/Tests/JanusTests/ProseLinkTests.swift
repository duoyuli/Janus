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
        let links = [whole, line].map { $0.runs.compactMap { $0.link?.absoluteURL }.map { $0.isFileURL ? $0.standardizedFileURL.path : $0.absoluteString } }
        #expect(links[0] == links[1], "a line leads where the whole text does")
        return links[0]
    }

    @Test func aPathIsSeenFromTheFolder() {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        #expect(leads("写在 [报告](docs/a.md) 里") == ["/work/books/docs/a.md"])
        #expect(leads("[a](./%E6%8A%A5%20%E5%91%8A.md) [b](/abs/b.pdf) [c](~/Downloads/c.pdf)") == ["/work/books/报 告.md", "/abs/b.pdf", home + "/Downloads/c.pdf"])
        #expect(leads("[w](https://example.com/a)") == ["https://example.com/a"])
    }

    @Test func theLineAfterAFileIsNoPartOfItsName() {
        #expect(leads("[a](a.swift:12) [b](README.md:3:1) [c](src/a.swift:12)")
            == ["/work/books/a.swift:12", "/work/books/README.md:3:1", "/work/books/src/a.swift:12"])
        #expect(leads("见 [报告](报告.md:3)，[`x`](x.md:4)") == ["/work/books/报告.md:3", "/work/books/x.md:4"])
        #expect(MDLink.file("/a.swift:12", exists: { _ in false }) == "/a.swift")
        #expect(MDLink.file("/a.swift:12:3", exists: { _ in false }) == "/a.swift")
        #expect(MDLink.file("/a:12", exists: { _ in true }) == "/a:12", "a file named so")
        #expect(MDLink.file("/a.swift", exists: { _ in false }) == "/a.swift")
    }

    @Test func aNameWithSpacesIsReadWhole() {
        for text in ["[a](a b.md)", "[a](<a b.md>)", "[a](a%20b.md)", "[a](a b.md \"说明\")", "[a]( <a b.md> )"] {
            #expect(leads(text) == ["/work/books/a b.md"], "\(text)")
        }
        #expect(leads("[a](a b.md:12)、[b](<周 报/c d.md:3>) (顺便) [c](e f.MD)") == ["/work/books/a b.md:12", "/work/books/周 报/c d.md:3", "/work/books/e f.MD"])
        #expect(leads("[a](报告(终稿).md) [b](报告 (终稿).md) [c](<报告 (终稿).md>)") == ["/work/books/报告(终稿).md", "/work/books/报告 (终稿).md", "/work/books/报告 (终稿).md"])
        #expect(leads(#"[a](a b \(1\).md) [b](100% 完成.md) [c](/abs/a b.md)"#) == ["/work/books/a b (1).md", "/work/books/100% 完成.md", "/abs/a b.md"])
        #expect(leads("[`a b.md`](a b.md)") == ["/work/books/a b.md"])
    }

    /// Only a Markdown file's name is joined: other words in brackets, an address and code stay as written.
    @Test func wordsInBracketsAreNoFile() {
        for text in ["[a](见 图 1)", "[a](b c.pdf)", "`[a](a b.md)`", "[a](a\nb.md)"] {
            #expect(leads(text).isEmpty, "\(text)")
            #expect(MDLink.namingFiles(text) == text)
        }
        let address = "[a](https://example.com/a b.md)"
        #expect(MDLink.namingFiles(address) == address)
    }

    @Test func anAddressIsNoFileWithALine() {
        let addresses = ["mailto:a@b.co", "tel:10086", "http://localhost:80", "https://example.com:8080/a.md:3"]
        #expect(leads(addresses.map { "[x](\($0))" }.joined(separator: " ")) == addresses)
        let code = "`[a](a.swift:12)`"
        #expect(MDLink.namingFiles(code) == code, "code stays as written")
    }

    @Test @MainActor func aFileThatIsGoneIsSaid() {
        let store = AppStores.forTests().root
        _ = DocLinks.handle(URL(fileURLWithPath: "/nowhere/图.png"), store: store)
        #expect(store.toast?.contains("图.png") == true)
    }
}
