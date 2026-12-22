import AppKit
import SwiftUI

/// The mark of an Agent's kind (`codex`, `claude`…), wherever an Agent itself is shown: a digital
/// employee has a face of their own (`Avatar`). The black ones are templates and take the text's
/// color; a kind without a mark gets its first letter.
///
/// `claude`, `codex` (OpenAI's) and `grok` come from https://whizi.io/tools/ai-logos/, `opencode`
/// and `pi` from lobe-icons 1.107.0 (MIT), `antigravity` from https://antigravity.google/. They are
/// their owners' marks, used only to say which Agent it is.
package struct AgentLogo: View {
    let kind: String
    let size: CGFloat

    package init(kind: String, size: CGFloat = 18) {
        self.kind = kind
        self.size = size
    }

    package var body: some View {
        Group {
            if let mark = Self.mark(kind) {
                Image(nsImage: mark).resizable().scaledToFit()
            } else {
                Text(kind.prefix(1).uppercased()).font(.system(size: size * 0.7, weight: .semibold))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    /// Kinds drawn in their own colors; the others are one color, the text's.
    private static let colored: Set<String> = ["claude", "antigravity"]

    @MainActor private static let marks: [String: NSImage] = {
        var found: [String: NSImage] = [:]
        for kind in ["claude", "codex", "grok", "opencode", "pi", "antigravity"] {
            let ext = kind == "antigravity" ? "png" : "svg"
            guard let url = resources?.appendingPathComponent("\(kind).\(ext)"), let image = NSImage(contentsOf: url)
            else { continue }
            image.isTemplate = !colored.contains(kind)
            found[kind] = image
        }
        return found
    }()

    /// `AgentLogos/` in Janus.app's Resources (package.sh copies it there), or in the package's
    /// resource bundle when run from source: an app bundle has none, and `Bundle.module` would stop
    /// the app looking for it.
    private static var resources: URL? {
        let bundle = Bundle.main.bundleURL.pathExtension == "app" ? Bundle.main : Bundle.module
        return bundle.url(forResource: "AgentLogos", withExtension: nil)
    }

    @MainActor static func mark(_ kind: String) -> NSImage? { marks[kind] }
}
