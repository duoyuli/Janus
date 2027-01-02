import AppKit
@testable import JanusDesign
@testable import JanusSession
import SwiftUI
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

/// A lazy list keeps the rows that left, for when they come back. With an `NSView` laid out in one of its rows, as the
/// square was, it keeps fewer: the sidebar with someone at work took
/// twice as long to scroll.
@Test @MainActor func aListWithSomeoneAtWorkKeepsItsRows() {
    func made(working: Bool) -> Int {
        var made = 0
        func row(_ n: Int) -> some View {
            made += 1
            return HStack { if working, n == 2 { Blink(color: .red).frame(width: 9, height: 9) }; Text(verbatim: "第 \(n) 行") }.frame(height: 30)
        }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 200, height: 400), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let host = NSHostingView(rootView: ScrollView { LazyVStack(spacing: 0) { ForEach(0..<100, id: \.self) { Row(n: $0, content: row) } } })
        window.contentView = host
        func settle() {
            host.layoutSubtreeIfNeeded()
            RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.005))
        }
        settle()
        guard let list = find(NSScrollView.self, in: host).first else { return -1 }
        // Down and at once back to the top; what the first times make is for good.
        for _ in 0..<4 {
            made = 0
            for y in 0...21 {
                list.contentView.setBoundsOrigin(NSPoint(x: 0, y: y * 120))
                list.reflectScrolledClipView(list.contentView)
                settle()
            }
        }
        return made
    }
    let still = made(working: false)
    #expect(made(working: true) <= still + 2, "as many as with no one at work: \(still)")
}

private struct Row<Content: View>: View {
    let n: Int
    let content: (Int) -> Content
    var body: some View { content(n) }
}
