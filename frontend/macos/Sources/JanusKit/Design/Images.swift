import AppKit
import CoreImage
import CoreImage.CIFilterBuiltins
import ImageIO
import SwiftUI

/// A square image preview.
struct Thumb: View {
    let image: NSImage?
    var size: CGFloat = 56
    var body: some View {
        Group {
            if let image { Image(nsImage: image).resizable().aspectRatio(contentMode: .fit).padding(2) }
            else { Image(systemName: "photo").foregroundStyle(.secondary) }
        }
        .frame(width: size, height: size)
        .background(Color.secondary.opacity(0.08))
        .clipShape(RoundedRectangle(cornerRadius: Radius.control))
        .overlay(RoundedRectangle(cornerRadius: Radius.control).strokeBorder(Color.line))
    }
}

/// Images stored with a run (a goal's, a message's), shown small, read from the service
/// (`GET /api/runs/{id}/image`); a click shows one large.
struct StoredImages: View {
    let run: RecordModel
    let paths: [String]
    var size: CGFloat = 72
    var body: some View {
        if !paths.isEmpty {
            HStack(spacing: 6) {
                ForEach(paths, id: \.self) { p in
                    ServedImage(api: run.api, url: "\(run.base)/image?path=\(API.q(p))", size: size,
                                label: L.text("图片 \((p as NSString).lastPathComponent)"), file: p)
                }
            }
        }
    }
}

/// A picture read from the service (`url`), shown small; a click shows it large. `file` is where
/// it is kept on this Mac, when it is a file.
struct ServedImage: View {
    let api: API
    let url: String
    let size: CGFloat
    let label: String
    var file: String?
    @Local private var thumb: NSImage?

    var body: some View {
        Thumb(image: thumb, size: size)
            .showsLarge(.served(url), label: label, file: file) { [api, url] in try? await api.data(url) }
            .task(id: url) {
                guard let data = try? await api.data(url) else { return }
                thumb = await Thumbnails.make(data, side: size)
            }
    }
}

/// What a picture's header says, read without decoding it.
struct PictureHeader {
    /// Its size in pixels and in points, turned as its orientation says. Points come from its
    /// resolution, as Preview reads them: a Retina screenshot (144 dpi) is half its pixels.
    let pixels: CGSize
    let points: CGSize

    init?(_ source: CGImageSource) {
        guard let props = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let w = props[kCGImagePropertyPixelWidth] as? Int, let h = props[kCGImagePropertyPixelHeight] as? Int, w > 0, h > 0 else { return nil }
        // Orientations 5 to 8 turn it a quarter.
        let turned = (5...8).contains(props[kCGImagePropertyOrientation] as? Int ?? 1)
        pixels = turned ? CGSize(width: h, height: w) : CGSize(width: w, height: h)
        let dpi = (props[kCGImagePropertyDPIWidth] as? Double).flatMap { $0 > 0 ? $0 : nil } ?? 72
        points = CGSize(width: pixels.width * 72 / dpi, height: pixels.height * 72 / dpi)
    }

    var longest: Int { Int(max(pixels.width, pixels.height)) }
}

enum Thumbnails {
    /// `data` cut down to `side` points at a Retina screen's scale, off the main thread. A goal's
    /// screenshot is thousands of pixels wide, and drawn into a 48-point thumbnail it was decoded
    /// whole on the main thread while the run page drew its first frame, and kept whole after.
    static func make(_ data: Data, side: CGFloat) async -> NSImage? {
        await Task.detached(priority: .userInitiated) { cut(data) { _ in side } }.value?.image
    }

    /// `data` cut down to be drawn at most `width` points wide, and the picture's own size in
    /// points (a document's picture is drawn at that size, or narrower).
    static func make(_ data: Data, width: CGFloat) async -> (image: NSImage, points: CGSize)? {
        await Task.detached(priority: .userInitiated) { cut(data) { width * max(1, $0.height / $0.width) } }.value
    }

    /// Cut so that its longest side is `side(its size in pixels)` points.
    private static func cut(_ data: Data, side: (CGSize) -> CGFloat) -> (image: NSImage, points: CGSize)? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil), let header = PictureHeader(source) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: Int(side(header.pixels) * 2),
        ]
        guard let cg = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        return (NSImage(cgImage: cg, size: NSSize(width: cg.width / 2, height: cg.height / 2)), header.points)
    }
}

/// Text drawn as a QR code (the pairing link, the code WeChat gives to bind the steward): only
/// drawn here, what it holds comes from the server.
enum QRCode {
    /// `text` as a QR code, drawn crisp at any size.
    static func image(_ text: String) -> NSImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        filter.correctionLevel = "M"
        guard let out = filter.outputImage?.transformed(by: CGAffineTransform(scaleX: 8, y: 8)),
              let cg = CIContext().createCGImage(out, from: out.extent) else { return nil }
        return NSImage(cgImage: cg, size: NSSize(width: out.extent.width, height: out.extent.height))
    }
}
