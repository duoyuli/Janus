import AppKit
@testable import JanusDesign
import SwiftUI
import Testing

/// The fonts of Markdown have the faces the system turns to written down in them, for speed (`Typeface.simplified`): the
/// words look as they do where SwiftUI has the system look for them.
@MainActor struct ReadingFontTests {
    private func drawn(_ font: Font) throws -> Data {
        let words = Text(verbatim: "3. 改了 file，金额、按「两位」输出；ends, with 1,234 — “好的”……2026 年，ok。").font(font).simplified().foregroundStyle(.black)
        let host = NSHostingView(rootView: words.frame(width: 640, height: 40, alignment: .leading).background(.white))
        host.frame = CGRect(x: 0, y: 0, width: 640, height: 40)
        host.layoutSubtreeIfNeeded()
        let shot = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: shot)
        return try #require(shot.tiffRepresentation)
    }

    @Test func theyLookAsTheSystemDrawsThem() throws {
        Typeface.register()
        func system(_ name: String, _ size: CGFloat, _ weight: Font.Weight = .regular) -> Font { .custom(name, fixedSize: size).weight(weight) }
        #expect(try drawn(ReadingFont.text.font) == drawn(system(Typeface.sans, 14)))
        #expect(try drawn(ReadingFont.text.strong) == drawn(system(Typeface.sans, 14).bold()))
        #expect(try drawn(ReadingFont.text.code) == drawn(system(Typeface.mono, 12.5)))
        #expect(try drawn(ReadingFont.second.font) == drawn(system(Typeface.sans, 15, .semibold)))
        #expect(try drawn(ReadingFont.second.code) == drawn(system(Typeface.mono, 13.5, .semibold)))
        // Blank pictures would be the same too.
        #expect(try drawn(ReadingFont.text.font) != drawn(ReadingFont.text.strong))
    }
}
