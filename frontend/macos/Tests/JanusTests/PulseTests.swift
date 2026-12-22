import AppKit
@testable import JanusDesign
@testable import JanusSession
import Testing

/// How many pixels `view` paints when its layers draw, on nothing.
@MainActor private func painted(_ view: NSView, _ size: CGSize) throws -> Int {
    view.frame = CGRect(origin: .zero, size: size)
    let layer = try #require(view.layer)
    layer.sublayers?.forEach { $0.displayIfNeeded() }
    let ctx = try #require(CGContext(data: nil, width: Int(size.width), height: Int(size.height), bitsPerComponent: 8, bytesPerRow: 0,
                                     space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
    layer.render(in: ctx)
    let rep = NSBitmapImageRep(cgImage: try #require(ctx.makeImage()))
    return (0 ..< rep.pixelsHigh).reduce(0) { n, y in n + (0 ..< rep.pixelsWide).count { (rep.colorAt(x: $0, y: y)?.alphaComponent ?? 0) > 0.1 } }
}

/// The square of someone at work fills its place: SwiftUI sizes such a view without asking it to
/// lay out, and a gradient of one color drew nothing.
@Test @MainActor func aBlinkingSquareIsPainted() throws {
    let view = PulseView()
    view.show(.blink(after: 0), .red, still: false)
    #expect(try painted(view, CGSize(width: 9, height: 9)) == 81)
}

/// Text in progress that does not fit is cut, not lost: a text layer drew nothing at all for it.
@Test @MainActor func shimmerTextThatDoesNotFitIsCut() throws {
    let view = ShimmerView()
    view.text = "正在工作 · 2 分 59 秒 · 运行 3 条命令 · 正在运行 pytest -q"
    #expect(try painted(view, CGSize(width: 120, height: 16)) > 100)
}
