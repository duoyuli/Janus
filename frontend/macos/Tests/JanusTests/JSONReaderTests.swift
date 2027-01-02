import Foundation
@testable import JanusBase
import Testing

// What the server says is read by `JSONReader`; JSONSerialization, which did before, says what is right.

private func foundation(_ text: Data) -> JSON? {
    (try? JSONSerialization.jsonObject(with: text, options: .fragmentsAllowed)).map(JSON.init(any:))
}

@Test(arguments: [
    "{}", "[]", " [ 1 , 2 ] ", "\"\"", "0", "-0", "-12", "1.5", "-0.25e-3", "1E+2", "123456789012345", "1234567890123456789", "true", "false", "null",
    #"{"a":{"b":[null,true,{"c":"d"}]},"e":""}"#, #"{"a":1,"b":"改动\n第 2 行\t\"引号\" \\ \/ \b\f\r"}"#, #""\u4e2d\u6587 \ud83d\ude00 \u00e9 \u0000""#, "\"😀 é 中\"",
    "\u{FEFF}{\"a\":1}", String(repeating: "[", count: 200) + String(repeating: "]", count: 200), "{\n  \"a\" : [\r\n ]\t}",
]) func whatIsSaidIsReadAsFoundationReadsIt(_ text: String) throws {
    let data = Data(text.utf8)
    #expect(try JSON.parse(data) == #require(foundation(data)))
}

@Test(arguments: [
    "{", "[1,", "[1,]", "[1 2]", "{\"a\"}", "{\"a\":}", "{\"a\":1,}", "{a:1}", "\"", "\"a\nb\"", #""\x""#, #""\u12""#, #""\ud83d""#, #""\ud83dx""#, #""\udc00""#, "tru", "nulll", "01", "-", "1.", ".5", "1e", "+1",
    "1 2", "]", "{\"a\":1]", "1e999", String(repeating: "[", count: 100_000),
]) func whatIsNotJSONIsRefused(_ text: String) {
    #expect(throws: CocoaError.self) { try JSON.parse(Data(text.utf8)) }
}

/// A reply cut off anywhere is refused and not read past its end; and one with a broken character in it.
@Test func aBrokenReplyIsRefused() throws {
    let whole = Data(#"{"rows":[{"id":-12.5e1,"text":"第一行\n\u4e2d\ud83d\ude00","ok":true,"none":null}]}"#.utf8)
    for n in 1..<whole.count { #expect(throws: CocoaError.self) { try JSON.parse(whole.prefix(n)) } }
    #expect(throws: CocoaError.self) { try JSON.parse(Data([0x22, 0xE4, 0xB8, 0x22])) }
    // A part of more data, whose bytes do not start at nought.
    #expect(try JSON.parse((Data("xx".utf8) + whole).dropFirst(2)) == JSON.parse(whole))
}
