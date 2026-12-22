@testable import JanusBase
@testable import JanusSolos
import JanusWire
import Testing

/// The memory page's filter: by kind, only the ones to check, and by words, all of them needed.
@Test func theMemoriesListedAreTheOnesAskedFor() {
    let list: [JSON] = [
        ["id": "1", "kind": "fact", "title": "Staging 每天重置", "hook": "", "body": "凌晨 3 点", "attentionLabel": ""],
        ["id": "2", "kind": "howto", "title": "怎么跑测试", "hook": "uv run pytest", "body": "", "attentionLabel": "依据的文件变了"],
    ]
    func ids(_ part: MemoryFilter.Part = .all, _ query: String = "") -> [String] { MemoryFilter(part: part, query: query).listed(list).map { $0["id"].str } }
    #expect(ids() == ["1", "2"])
    #expect(ids(.kind("fact")) == ["1"] && ids(.attention) == ["2"])
    #expect(ids(.all, "staging 凌晨") == ["1"], "in the title and the body, whatever the case")
    #expect(ids(.all, "staging pytest").isEmpty && ids(.attention, "staging").isEmpty)
    #expect(ids(.all, "  ") == ["1", "2"])
}
