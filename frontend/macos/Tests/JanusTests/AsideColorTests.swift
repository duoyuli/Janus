import AppKit
import SwiftUI
import Testing
@testable import JanusDesign
@testable import JanusKit

/// `color` drawn in `appearance` over `ground` (what a translucent system color comes to on the
/// card), as sRGB.
@MainActor private func resolved(_ color: NSColor, in appearance: NSAppearance.Name, over ground: NSColor) throws -> NSColor {
    var out: NSColor?
    try #require(NSAppearance(named: appearance)).performAsCurrentDrawingAppearance {
        let c = color.usingColorSpace(.sRGB), g = ground.usingColorSpace(.sRGB)
        if let c, let g {
            let a = c.alphaComponent
            out = NSColor(srgbRed: c.redComponent * a + g.redComponent * (1 - a), green: c.greenComponent * a + g.greenComponent * (1 - a),
                          blue: c.blueComponent * a + g.blueComponent * (1 - a), alpha: 1)
        }
    }
    return try #require(out)
}

/// WCAG contrast between two opaque sRGB colors.
private func contrast(_ a: NSColor, _ b: NSColor) -> CGFloat {
    func luminance(_ c: NSColor) -> CGFloat {
        let lin = { (v: CGFloat) in v <= 0.03928 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4) }
        return 0.2126 * lin(c.redComponent) + 0.7152 * lin(c.greenComponent) + 0.0722 * lin(c.blueComponent)
    }
    let (x, y) = (luminance(a), luminance(b))
    return (max(x, y) + 0.05) / (min(x, y) + 0.05)
}

/// What an agent says along the way stays well behind its reply in both appearances: in dark the
/// system's secondary label stood on the card almost as bright as the reply.
@Test @MainActor func asideTextStaysBehindTheReply() throws {
    for appearance in [NSAppearance.Name.aqua, .darkAqua] {
        let card = try resolved(NSColor(Color.card), in: appearance, over: .black)
        let aside = try resolved(.aside, in: appearance, over: card)
        let reply = try resolved(.labelColor, in: appearance, over: card)
        #expect(contrast(aside, card) > 3.5, "\(appearance.rawValue): still readable")
        #expect(contrast(reply, card) / contrast(aside, card) > 2.5, "\(appearance.rawValue): apart from the reply")
    }
    // Light keeps the system's secondary label.
    let light = try resolved(.aside, in: .aqua, over: .white), secondary = try resolved(.secondaryLabelColor, in: .aqua, over: .white)
    #expect(contrast(light, secondary) < 1.01)
}
