import Testing

/// `API.url` is the one place a request names its language: no screen writes `lang=` itself, so
/// none can forget it or write it twice.
@Test func noRequestWritesItsLanguageByHand() throws {
    let found = try lines(containing: "lang=", except: ["API.swift"])
    #expect(found.isEmpty, "let API.url add the language: \(found)")
}
