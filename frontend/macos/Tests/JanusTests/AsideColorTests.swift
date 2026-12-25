import AppKit
@testable import JanusDesign
import SwiftUI
import Testing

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

/// What an agent says along the way stays well behind its reply in both appearances, and readable.
@Test @MainActor func asideTextStaysBehindTheReply() throws {
    for appearance in [NSAppearance.Name.aqua, .darkAqua] {
        let page = try resolved(NSColor(Color.pane), in: appearance, over: .black)
        let aside = try resolved(NSColor(Color.dim), in: appearance, over: page)
        let reply = try resolved(NSColor(Color.ink), in: appearance, over: page)
        #expect(contrast(aside, page) > 3.5, "\(appearance.rawValue): still readable")
        #expect(contrast(reply, page) / contrast(aside, page) > 1.9, "\(appearance.rawValue): apart from the reply")
    }
}

/// Light: the faintest text is read on every ground it stands on (4.5, WCAG AA), the darker ones taking
/// `dim` in its place, and is still told from `dim`.
@Test @MainActor func faintTextIsReadable() throws {
    let look = NSAppearance.Name.aqua
    let on = { (ground: Color, under: Color) in try resolved(NSColor(ground), in: look, over: resolved(NSColor(under), in: look, over: .white)) }
    let grounds = try [("window", on(.base, .base)), ("pane", on(.pane, .pane)), ("card", on(.up, .up)), ("waiting", on(.youGround, .pane))]
    let lit = try [("chip", on(.up2, .pane)), ("picked", on(.picked, .base)), ("said", on(.said, .pane)),
                   ("added", on(.add.opacity(0.12), .base)), ("removed", on(.del.opacity(0.12), .base))]
    for (dark, places) in [(false, grounds), (true, lit)] {
        for (name, ground) in places {
            let value = try contrast(resolved(NSColor(Color.faint(on: dark)), in: look, over: ground), ground)
            #expect(value >= 4.5, "\(name): \(value)")
        }
    }
    let pane = grounds[1].1
    let (faint, dim) = try (contrast(on(.faint, .pane), pane), contrast(on(.dim, .pane), pane))
    #expect(dim / faint > 1.2, "\(faint) beside \(dim)")
}
