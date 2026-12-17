import AppKit
import CoreImage
import CoreImage.CIFilterBuiltins
import ImageIO
import SwiftUI

/// A square image preview; a click opens the file when there is one.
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
/// (`GET /api/runs/{id}/image`); a click opens one in Preview.
struct StoredImages: View {
    let run: RunModel
    let paths: [String]
    var size: CGFloat = 72
    var body: some View {
        if !paths.isEmpty {
            HStack(spacing: 6) {
                ForEach(paths, id: \.self) { p in
                    ServedImage(api: run.api, url: "\(run.base)/image?path=\(API.q(p))", size: size,
                                label: L.text("图片 \((p as NSString).lastPathComponent)"), click: .preview(p))
                }
            }
        }
    }
}

/// A picture read from the service (`url`), shown small. A click opens the file on this Mac in
/// Preview, or shows the picture large over the page.
struct ServedImage: View {
    enum Click {
        /// The file at this path, in Preview.
        case preview(String)
        /// The picture read, large in a popover while this names it (`AppStore.shownLarge`).
        case enlarge(Binding<LargeImageKey?>)
    }

    let api: API
    let url: String
    let size: CGFloat
    let label: String
    let click: Click
    @Local private var thumb: NSImage?

    var body: some View {
        Button {
            switch click {
            case .preview(let path): NSWorkspace.shared.open(URL(fileURLWithPath: path))
            case .enlarge(let shown): shown.wrappedValue = .served(url)
            }
        } label: { Thumb(image: thumb, size: size) }
            .buttonStyle(.plain).accessibilityLabel(label)
            .help(enlarges ? L.text("看大图，可以双指缩放或按 ⌘+ ⌘-") : L.text("在预览中打开"))
            .largeImage(key: .served(url), shown: shown) { [api, url] in try? await api.data(url) }
            .task(id: url) {
                guard let data = try? await api.data(url) else { return }
                thumb = await Thumbnails.make(data, side: size)
            }
    }

    private var shown: Binding<LargeImageKey?> { if case .enlarge(let s) = click { s } else { .constant(nil) } }
    private var enlarges: Bool { if case .enlarge = click { true } else { false } }
}

enum Thumbnails {
    /// `data` cut down to `side` points at a Retina screen's scale, off the main thread. A goal's
    /// screenshot is thousands of pixels wide, and drawn into a 48-point thumbnail it was decoded
    /// whole on the main thread while the run page drew its first frame, and kept whole after.
    static func make(_ data: Data, side: CGFloat) async -> NSImage? {
        await Task.detached(priority: .userInitiated) { cut(data, side: side) }.value
    }

    private static func cut(_ data: Data, side: CGFloat) -> NSImage? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: Int(side * 2),
        ]
        guard let cg = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        return NSImage(cgImage: cg, size: NSSize(width: cg.width / 2, height: cg.height / 2))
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
