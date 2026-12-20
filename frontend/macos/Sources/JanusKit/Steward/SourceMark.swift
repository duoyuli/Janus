import AppKit
import JanusWire
import SwiftUI

/// What a steward source is drawn with, in the add menu, on its card and in its sheet: the app's
/// own icon for what is on this Mac (a folder, Terminal for agent sessions, Calendar, Reminders,
/// Notes), the red bell System Settings shows for notifications, the service's mark on a plate
/// for an account, and a server on a grey plate for an MCP server of the person's own.
@MainActor
enum SourceMark {
    private static var made: [String: NSImage] = [:]

    /// The mark of a source of `kind` (and `preset`, for a connector), as the server names them,
    /// `size` points square.
    static func image(kind: String, preset: String, size: CGFloat) -> NSImage {
        let kind = SourceKind(rawValue: kind), preset = ConnectorPreset(rawValue: preset)
        let key = "\(kind?.rawValue ?? "")/\(kind == .connector ? preset?.rawValue ?? "" : "")/\(size)"
        if let image = made[key] { return image }
        let image = draw(kind, preset, size)
        made[key] = image
        return image
    }

    private static func draw(_ kind: SourceKind?, _ preset: ConnectorPreset?, _ size: CGFloat) -> NSImage {
        switch (kind, preset) {
        case (.folder, _): sized(NSWorkspace.shared.icon(for: .folder), size)
        case (.sessions, _): app("com.apple.Terminal", size)
        case (.notifications, _): plate(size, .systemRed, symbol("bell.badge.fill"))
        case (.connector, .calendar): app("com.apple.iCal", size)
        case (.connector, .reminders): app("com.apple.reminders", size)
        case (.connector, .notes): app("com.apple.Notes", size)
        case (.connector, .github): plate(size, NSColor(srgbRed: 0.12, green: 0.14, blue: 0.16, alpha: 1), brand("github", "#FFFFFF"))
        case (.connector, .gmail): plate(size, .white, brand("gmail", "#EA4335"))
        case (.connector, .notion): plate(size, .white, brand("notion", "#000000"))
        case (.connector, .custom), (.connector, nil), (nil, _):
            plate(size, NSColor(srgbRed: 0.45, green: 0.49, blue: 0.55, alpha: 1), symbol("server.rack"))
        }
    }

    /// An app's icon from where macOS keeps it; a generic app's when it is gone.
    private static func app(_ bundle: String, _ size: CGFloat) -> NSImage {
        let icon = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundle)
            .map { NSWorkspace.shared.icon(forFile: $0.path) } ?? NSWorkspace.shared.icon(for: .application)
        return sized(icon, size)
    }

    private static func sized(_ icon: NSImage, _ size: CGFloat) -> NSImage {
        NSImage(size: NSSize(width: size, height: size), flipped: false) { r in
            icon.draw(in: r)
            return true
        }
    }

    /// A rounded plate the size of an app icon's body, `glyph` centred on it.
    private static func plate(_ size: CGFloat, _ fill: NSColor, _ glyph: NSImage?) -> NSImage {
        NSImage(size: NSSize(width: size, height: size), flipped: false) { r in
            // An app icon leaves about a tenth of its square around its body.
            let body = r.insetBy(dx: r.width * 0.09, dy: r.height * 0.09)
            let shape = NSBezierPath(roundedRect: body, xRadius: body.width * 0.23, yRadius: body.height * 0.23)
            NSGraphicsContext.saveGraphicsState()
            let shadow = NSShadow()
            shadow.shadowColor = .black.withAlphaComponent(0.22)
            shadow.shadowOffset = NSSize(width: 0, height: -r.height * 0.02)
            shadow.shadowBlurRadius = r.height * 0.03
            shadow.set()
            fill.setFill()
            shape.fill()
            NSGraphicsContext.restoreGraphicsState()
            NSColor.black.withAlphaComponent(0.1).setStroke()
            shape.lineWidth = 0.5
            shape.stroke()
            if let glyph {
                let side = body.width * 0.6, k = min(side / glyph.size.width, side / glyph.size.height)
                let w = glyph.size.width * k, h = glyph.size.height * k
                glyph.draw(in: NSRect(x: body.midX - w / 2, y: body.midY - h / 2, width: w, height: h))
            }
            return true
        }
    }

    private static func symbol(_ name: String) -> NSImage? {
        NSImage(systemSymbolName: name, accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: 64, weight: .medium).applying(.init(paletteColors: [.white])))
    }

    /// A service's mark, filled with `color` (`#RRGGBB`).
    private static func brand(_ name: String, _ color: String) -> NSImage? {
        guard let d = marks[name] else { return nil }
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path fill=\"\(color)\" d=\"\(d)\"/></svg>"
        return NSImage(data: Data(svg.utf8))
    }

    /// The services' marks as SVG paths on a 24-point square, from Simple Icons (CC0).
    private static let marks: [String: String] = [
        "github": "M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12",
        "gmail": "M24 5.457v13.909c0 .904-.732 1.636-1.636 1.636h-3.819V11.73L12 16.64l-6.545-4.91v9.273H1.636A1.636 1.636 0 0 1 0 19.366V5.457c0-2.023 2.309-3.178 3.927-1.964L5.455 4.64 12 9.548l6.545-4.91 1.528-1.145C21.69 2.28 24 3.434 24 5.457z",
        "notion": "M4.459 4.208c.746.606 1.026.56 2.428.466l13.215-.793c.28 0 .047-.28-.046-.326L17.86 1.968c-.42-.326-.981-.7-2.055-.607L3.01 2.295c-.466.046-.56.28-.374.466zm.793 3.08v13.904c0 .747.373 1.027 1.214.98l14.523-.84c.841-.046.935-.56.935-1.167V6.354c0-.606-.233-.933-.748-.887l-15.177.887c-.56.047-.747.327-.747.933zm14.337.745c.093.42 0 .84-.42.888l-.7.14v10.264c-.608.327-1.168.514-1.635.514-.748 0-.935-.234-1.495-.933l-4.577-7.186v6.952L12.21 19s0 .84-1.168.84l-3.222.186c-.093-.186 0-.653.327-.746l.84-.233V9.854L7.822 9.76c-.094-.42.14-1.026.793-1.073l3.456-.233 4.764 7.279v-6.44l-1.215-.139c-.093-.514.28-.887.747-.933zM1.936 1.035l13.31-.98c1.634-.14 2.055-.047 3.082.7l4.249 2.986c.7.513.934.653.934 1.213v16.378c0 1.026-.373 1.634-1.68 1.726l-15.458.934c-.98.047-1.448-.093-1.962-.747l-3.129-4.06c-.56-.747-.793-1.306-.793-1.96V2.667c0-.839.374-1.54 1.447-1.632z",
    ]
}

/// A source's mark as a view.
struct SourceMarkView: View {
    let kind: String
    var preset: String = ""
    var size: CGFloat = 18

    var body: some View {
        Image(nsImage: SourceMark.image(kind: kind, preset: preset, size: size))
            .frame(width: size, height: size).accessibilityHidden(true)
    }
}
