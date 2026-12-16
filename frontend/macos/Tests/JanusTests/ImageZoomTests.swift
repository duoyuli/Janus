import AppKit
import Testing
@testable import Janus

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

@Test func theViewOpensWholeAndItsKeysZoomIt() {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 2880, pixelsHigh: 1800, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
                               isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let image = NSImage(size: NSSize(width: 1440, height: 900))
    image.addRepresentation(rep)
    let zoom = ImageZoom(image)
    #expect(zoom == screenshot)
    let view = ZoomScrollView(image: image, zoom: zoom)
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
