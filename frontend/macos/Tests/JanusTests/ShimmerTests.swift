import AppKit
@testable import JanusSession
import Testing

/// The brightness of the color `ShimmerView` hands its `index`th text layer, read outside any
/// appearance: what the layer draws with, whatever appearance it draws in.
@MainActor private func brightness(_ view: ShimmerView, layer index: Int) throws -> CGFloat {
    let layer = try #require(view.layer?.sublayers?[index] as? CATextLayer)
    let string = try #require(layer.string as? NSAttributedString)
    let color = try #require(string.attribute(.foregroundColor, at: 0, effectiveRange: nil) as? NSColor)
    return try #require(NSColor(cgColor: color.cgColor)?.usingColorSpace(.sRGB)).brightnessComponent
}

/// Text in progress is light on a dark window, in its secondary color and under the light: the
/// system colors, left dynamic, resolved in the default light appearance and drew it black.
@Test @MainActor func shimmerTextFollowsTheAppearance() throws {
    let view = ShimmerView()
    view.appearance = NSAppearance(named: .darkAqua)
    view.text = "运行 2 条命令"
    #expect(try brightness(view, layer: 0) > 0.5)
    #expect(try brightness(view, layer: 1) > 0.9)

    view.appearance = NSAppearance(named: .aqua)
    view.viewDidChangeEffectiveAppearance()
    #expect(try brightness(view, layer: 0) < 0.5)
    #expect(try brightness(view, layer: 1) < 0.1)
}
