import AppKit
import ImageIO
import Testing
@testable import JanusDesign
@testable import JanusKit

/// A Retina screenshot: 2880×1800 pixels, 1440×900 points.
private let screenshot = ImageZoom(points: CGSize(width: 1440, height: 900), pixels: CGSize(width: 2880, height: 1800))

@Test func aLargePictureOpensWholeInTheSameRoomAsBefore() {
    // The width binds: 720 / 1440.
    #expect(screenshot.fit == 0.5 && screenshot.frame == CGSize(width: 720, height: 450))
    // Four screen points for each of its pixels at the closest.
    #expect(screenshot.most == 8)
}

@Test func aSmallPictureOpensAtItsOwnSize() {
    let small = ImageZoom(points: CGSize(width: 200, height: 100), pixels: CGSize(width: 200, height: 100))
    #expect(small.fit == 1 && small.frame == CGSize(width: 200, height: 100))
    #expect(small.most == 4)
}

@Test func zoomStaysBetweenTheWholePictureAndTheClosest() {
    let z = screenshot
    #expect(z.clamp(0.1) == z.fit && z.clamp(100) == z.most)
    // ⌘+ goes up by steps and stops at the closest.
    var m = z.fit
    for _ in 0..<20 { m = z.zoomIn(m) }
    #expect(m == z.most)
    // ⌘- comes back down and lands exactly on the whole picture, not a hair over it.
    for _ in 0..<20 { m = z.zoomOut(m) }
    #expect(m == z.fit && z.fits(m))
    #expect(z.zoomOut(z.fit * 1.4) == z.fit)
    #expect(z.zoomIn(z.fit) == z.fit * ImageZoom.step)
}

@Test func doubleClickGoesInAndBackOut() {
    let z = screenshot
    // From the whole picture in to its own size, then back.
    #expect(z.toggled(z.fit) == 1)
    #expect(z.toggled(1) == z.fit)
    #expect(z.toggled(5) == z.fit)
    // A picture already at its own size goes in to twice that.
    let small = ImageZoom(points: CGSize(width: 200, height: 100), pixels: CGSize(width: 200, height: 100))
    #expect(small.toggled(1) == 2 && small.toggled(2) == 1)
}

@Test func aPictureWithoutSizeDoesNotZoom() {
    let none = ImageZoom(points: .zero, pixels: .zero)
    #expect(none.fit == 1 && none.most == 1 && none.zoomIn(1) == 1)
}

/// A picture's bytes, `w`×`h` pixels at `dpi`.
private func picture(_ w: Int, _ h: Int, dpi: Double = 72) -> Data {
    let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let out = NSMutableData()
    let dest = CGImageDestinationCreateWithData(out, "public.png" as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, ctx.makeImage()!, [kCGImagePropertyDPIWidth: dpi, kCGImagePropertyDPIHeight: dpi] as CFDictionary)
    CGImageDestinationFinalize(dest)
    return out as Data
}

@Test func aPictureIsDecodedAtItsOwnSizeInPoints() throws {
    // A Retina screenshot is saved at 144 dpi: half its pixels, as Preview shows it.
    let retina = try #require(LargePicture.decode(picture(2880, 1800, dpi: 144)))
    #expect(retina.image.width == 2880 && retina.points == CGSize(width: 1440, height: 900))
    #expect(ImageZoom(retina) == screenshot)
    let plain = try #require(LargePicture.decode(picture(300, 200)))
    #expect(plain.points == CGSize(width: 300, height: 200))
    #expect(LargePicture.decode(Data("not a picture".utf8)) == nil)
}

@Test func aHugePictureIsDecodedCutDownButKeepsItsSize() throws {
    let huge = try #require(LargePicture.decode(picture(10000, 500)))
    #expect(huge.image.width == LargePicture.longest && huge.points == CGSize(width: 10000, height: 500))
}

@Test func theViewOpensWholeAndItsKeysZoomIt() throws {
    let image = try #require(LargePicture.decode(picture(2880, 1800, dpi: 144)))
    let zoom = ImageZoom(image)
    #expect(zoom == screenshot)
    let view = ZoomScrollView(image: image.image, zoom: zoom)
    #expect(view.frame.size == zoom.frame)
    #expect(view.minMagnification == zoom.fit && view.maxMagnification == zoom.most && view.magnification == zoom.fit)
    func key(_ k: String, _ flags: NSEvent.ModifierFlags = .command) -> Bool {
        view.performKeyEquivalent(with: NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil,
                                                         characters: k, charactersIgnoringModifiers: k, isARepeat: false, keyCode: 0)!)
    }
    // ⌘+ ⌘= ⌘- ⌘0 are the view's; other keys and ⌥⌘= are not.
    #expect(key("=") && key("+") && key("-") && key("0"))
    #expect(!key("a") && !key("=", [.command, .option]) && !key("=", []))
}

@Test func theWheelZoomsByNotchesOrPoints() {
    let z = screenshot
    #expect(z.wheeled(z.fit, up: 1, precise: false) == z.fit * ImageZoom.notch)
    #expect(z.wheeled(1, up: 10, precise: true) == pow(ImageZoom.point, 10))
    // Within the range, as the keys are.
    #expect(z.wheeled(z.fit, up: -3, precise: false) == z.fit && z.wheeled(z.most, up: 5, precise: false) == z.most)
}

/// ⌘ with the wheel zooms about the pointer: the spot of the picture under it stays under it, on
/// a Mac with a trackpad and on one with only a mouse, where the scroll bars take room of their own.
@MainActor @Test(arguments: [NSScroller.Style.overlay, .legacy])
func commandAndTheWheelZoomAboutThePointer(scrollBars: NSScroller.Style) throws {
    let image = try #require(LargePicture.decode(picture(2880, 1800, dpi: 144)))
    let zoom = ImageZoom(image)
    let view = ZoomScrollView(image: image.image, zoom: zoom)
    // What the system asks for: legacy where there is no trackpad or 「显示滚动条」 is 「始终」.
    view.scrollerStyle = scrollBars
    // The view keeps its scroll bars over the picture, and so do the bars themselves.
    #expect(view.scrollerStyle == .overlay && view.horizontalScroller?.scrollerStyle == .overlay && view.verticalScroller?.scrollerStyle == .overlay)
    let window = NSWindow(contentRect: NSRect(origin: .zero, size: zoom.frame), styleMask: [.borderless], backing: .buffered, defer: false)
    window.contentView = view
    view.layoutSubtreeIfNeeded()
    // Off the middle, in the window.
    let pointer = NSPoint(x: 180, y: 300)
    func wheel(_ notches: Int32, _ flags: CGEventFlags) throws {
        let cg = try #require(CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: notches, wheel2: 0, wheel3: 0))
        let screen = window.convertPoint(toScreen: pointer)
        cg.location = CGPoint(x: screen.x, y: (NSScreen.screens.first?.frame.height ?? 0) - screen.y)
        cg.flags = flags
        view.scrollWheel(with: try #require(NSEvent(cgEvent: cg)))
    }
    let before = view.contentView.convert(pointer, from: nil)
    try wheel(2, .maskCommand)
    #expect(abs(view.magnification - zoom.fit * ImageZoom.notch * ImageZoom.notch) < 0.0001)
    let after = view.contentView.convert(pointer, from: nil)
    #expect(abs(after.x - before.x) < 1 && abs(after.y - before.y) < 1)
    // Without ⌘ the wheel moves about the picture and does not zoom.
    let m = view.magnification
    try wheel(2, [])
    #expect(view.magnification == m)
}

/// A double-click while a zoom is on its way goes from where it is going, as the keys step: ⌘+ from
/// the whole picture, then a double-click before the zoom got there, goes back to the whole picture
/// (it went on in, as from the whole picture, when it read the magnification of the moment).
@MainActor @Test func aDoubleClickDuringAZoomGoesFromWhereItIsGoing() throws {
    let image = try #require(LargePicture.decode(picture(2880, 1800, dpi: 144)))
    let zoom = ImageZoom(image)
    let view = ZoomScrollView(image: image.image, zoom: zoom)
    view.step(.zoomIn)
    #expect(view.zooming == zoom.zoomIn(zoom.fit))
    view.toggle(at: NSPoint(x: view.bounds.midX, y: view.bounds.midY))
    #expect(view.zooming == zoom.fit)
}
