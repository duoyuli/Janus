import AppKit
@testable import JanusBase
@testable import JanusDesign
import SwiftUI
import Testing

/// The strongest contrast (WCAG) between two pixels of `view`, drawn over a page; `inside` its own
/// ground, leaving out the page round it.
@MainActor
private func contrast(_ view: some View, _ look: NSAppearance.Name, inside: Bool = false) -> Double {
    let host = NSHostingView(rootView: view.padding(1).background(Color.pane))
    host.appearance = NSAppearance(named: look)
    host.frame = NSRect(origin: .zero, size: host.fittingSize)
    host.layoutSubtreeIfNeeded()
    guard let shot = host.bitmapImageRepForCachingDisplay(in: host.bounds) else { return 0 }
    host.cacheDisplay(in: host.bounds, to: shot)
    func linear(_ v: CGFloat) -> Double { v <= 0.03928 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4) }
    var (least, most) = (1.0, 0.0)
    let edge = inside ? 5 * shot.pixelsWide / Int(host.bounds.width) : 0
    for x in edge..<shot.pixelsWide - edge {
        for y in edge..<shot.pixelsHigh - edge {
            guard let c = shot.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
            let l = 0.2126 * linear(c.redComponent) + 0.7152 * linear(c.greenComponent) + 0.0722 * linear(c.blueComponent)
            (least, most) = (min(least, l), max(most, l))
        }
    }
    return (most + 0.05) / (least + 0.05)
}

/// What cannot be pressed now is quieter, and still seen: at least 3:1, in both looks. A button that
/// fades as a whole, or is faded once more by the system, falls under it.
@MainActor
@Test(arguments: [NSAppearance.Name.aqua, .darkAqua])
func whatCannotBePressedIsStillSeen(look: NSAppearance.Name) {
    func check(_ what: String, _ view: some View, inside: Bool = false) {
        let off = contrast(view.disabled(true), look, inside: inside)
        #expect(off >= 3, "\(what), \(look.rawValue): \(off)")
    }
    check("send", SendButton(label: "Send", enabled: false) {}, inside: true)
    #expect(contrast(SendButton(label: "Send", enabled: false, busy: true) {}, look, inside: true) >= 4.5, "the spinner, \(look.rawValue)")
    // A mark thick enough that some of it is not softened at its edge.
    let mark = Rectangle().frame(width: 8, height: 8)
    check("primary", Button {} label: { mark }.buttonStyle(.primary), inside: true)
    check("fill", Button {} label: { mark }.buttonStyle(.fill), inside: true)
    check("line", Button {} label: { mark }.buttonStyle(.line))
    check("delete", Button(role: .destructive) {} label: { mark }.buttonStyle(.line))
    check("bare", Button {} label: { mark.foregroundStyle(Color.dim) }.buttonStyle(.bare))
    check("text link", Button {} label: { mark.foregroundStyle(Color.dim) }.buttonStyle(.textLink))
    check("option", Button {} label: { mark }.buttonStyle(.option))
    check("field", Button {} label: { mark }.buttonStyle(.fieldChoice))
    check("icon", IconButton(symbol: "square.fill", label: "Close") {})
    check("switch on", Toggle("", isOn: .constant(true)).toggleStyle(.janus), inside: true)
    check("switch off", Toggle("", isOn: .constant(false)).toggleStyle(.janus), inside: true)
}
