import AppKit
import JanusBase
import SwiftUI
import WebKit

/// Draws the Mermaid an agent wrote, as a picture: with the service's page (`GET /api/diagram-page`) in a web view that is never
/// shown. The words go to the page as an argument, the page reaches nothing and goes nowhere, and what comes back is
/// a PDF. One at a time; the web view goes away when there is nothing to draw.
// @project-doc docs/decisions/20270101-diagrams.md#hidden_web_view
@MainActor
package final class DiagramPainter {
    package struct Picture: Sendable {
        package let pdf: Data
        package let size: CGSize
    }

    /// What is longer is no diagram anyone reads, and stays as it is written.
    nonisolated static let longest = 20_000
    /// The largest side a picture may have, in points.
    private static let largest: CGFloat = 12_000

    private let patience: Duration
    private let idle: Duration
    private var page: (@Sendable () async -> String?)?
    private(set) var web: Web?
    /// The one before in the line.
    private var last: Task<Void, Never>?
    private var resting: Task<Void, Never>?
    private let kept = NSCache<NSString, Kept>()
    /// What took too long once, as with the Mac asleep meanwhile, or whose page was gone: tried once more, the next time it is looked at.
    private var failed: Set<NSString> = []

    private final class Kept {
        /// Nil for what cannot be drawn: it is not tried again.
        let picture: Picture?
        init(_ picture: Picture?) { self.picture = picture }
    }

    package init(patience: Duration = .seconds(10), idle: Duration = .seconds(30)) {
        (self.patience, self.idle) = (patience, idle)
        kept.countLimit = 200
        kept.totalCostLimit = 32 << 20
    }

    /// Where the page comes from: the service the app is at.
    package func reads(_ page: @escaping @Sendable () async -> String?) { self.page = page }

    /// The picture, if it was drawn before.
    func drawn(_ source: String, dark: Bool) -> Picture? { kept.object(forKey: Self.key(source, dark))?.picture }

    /// The picture of `source`; nil where there is none to be had.
    package func draw(_ source: String, dark: Bool) async -> Picture? {
        let key = Self.key(source, dark)
        if let known = kept.object(forKey: key) { return known.picture }
        guard source.utf16.count <= Self.longest, !source.allSatisfy(\.isWhitespace) else { return nil }
        let before = last
        let mine = Task {
            await before?.value
            guard !Task.isCancelled, kept.object(forKey: key) == nil else { return }
            await paint(source, dark, key)
        }
        last = mine
        // One that is no longer looked at leaves the line.
        await withTaskCancellationHandler { await mine.value } onCancel: { mine.cancel() }
        return kept.object(forKey: key)?.picture
    }

    private static func key(_ source: String, _ dark: Bool) -> NSString { "\(dark)|\(source)" as NSString }

    private func paint(_ source: String, _ dark: Bool, _ key: NSString) async {
        resting?.cancel()
        // The system took its process back meanwhile.
        if web?.gone == true { web = nil }
        defer {
            resting = Task {
                try? await Task.sleep(for: idle)
                if !Task.isCancelled { web = nil }
            }
        }
        if web == nil {
            // Without the page, as while the service starts, it is asked for again the next time.
            guard let html = await page?(), !html.isEmpty else { return }
            let opened = Web()
            guard await within(patience, { await opened.open(html) }) == true else { return opened.leave() }
            web = opened
        }
        guard let web else { return }
        let picture = await within(patience) { await web.draw(source, dark ? "dark" : "light", largest: Self.largest) }
        // Too slow, or its process is gone: the next one starts anew.
        let gone = web.gone
        if picture == nil || gone { web.leave(); self.web = nil }
        // Once, neither says that it cannot be drawn.
        if (picture ?? nil) == nil, gone || picture == nil, failed.insert(key).inserted { return }
        kept.setObject(Kept(picture ?? nil), forKey: key, cost: source.utf16.count + (picture??.pdf.count ?? 0))
    }

    /// What `work` comes to, or nil if it takes longer; it is then left behind.
    private func within<T: Sendable>(_ limit: Duration, _ work: @escaping @MainActor () async -> T) async -> T? {
        await withCheckedContinuation { told in
            var first = true
            let tell = { (value: T?) in
                if first { first = false; told.resume(returning: value) }
            }
            let clock = Task {
                try? await Task.sleep(for: limit)
                if !Task.isCancelled { tell(nil) }
            }
            Task { tell(await work()); clock.cancel() }
        }
    }

    /// The web view with the page in it. It keeps nothing, opens its one page and follows no link.
    final class Web: NSObject, WKNavigationDelegate {
        private(set) var view: WKWebView?
        private var opened: CheckedContinuation<Bool, Never>?
        private var loading = false
        private(set) var gone = false

        override init() {
            let settings = WKWebViewConfiguration()
            settings.websiteDataStore = .nonPersistent()
            settings.preferences.javaScriptCanOpenWindowsAutomatically = false
            super.init()
            view = WKWebView(frame: NSRect(x: 0, y: 0, width: 800, height: 600), configuration: settings)
            view?.navigationDelegate = self
        }

        func open(_ html: String) async -> Bool {
            loading = true
            return await withCheckedContinuation {
                opened = $0
                view?.loadHTMLString(html, baseURL: nil)
            }
        }

        func draw(_ source: String, _ theme: String, largest: CGFloat) async -> Picture? {
            guard let size = await measure(source, theme), size.width > 0, size.height > 0, max(size.width, size.height) <= largest, let view else { return nil }
            let whole = WKPDFConfiguration()
            whole.rect = CGRect(origin: .zero, size: size)
            guard let pdf = try? await view.pdf(configuration: whole) else { return nil }
            return Picture(pdf: pdf, size: size)
        }

        /// Draws it and says how large it is. Waiting for the answer does not hold the view: a page that never answers
        /// keeps its process at work until the view is gone (`leave`).
        private func measure(_ source: String, _ theme: String) async -> CGSize? {
            await withCheckedContinuation { told in
                guard let view else { return told.resume(returning: nil) }
                view.callAsyncJavaScript("return await draw(source, theme)", arguments: ["source": source, "theme": theme], in: nil, in: .page) { answer in
                    let size = (try? answer.get()) as? [String: Any]
                    guard let width = size?["width"] as? CGFloat, let height = size?["height"] as? CGFloat else { return told.resume(returning: nil) }
                    told.resume(returning: CGSize(width: width, height: height))
                }
            }
        }

        /// Given up on: the view goes, and with it its process, whatever that is at.
        func leave() {
            finish(false)
            view = nil
        }

        private func finish(_ well: Bool) {
            opened?.resume(returning: well)
            opened = nil
        }

        func webView(_ view: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
            defer { loading = false }
            return loading && action.request.url?.absoluteString == "about:blank" ? .allow : .cancel
        }

        func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) { finish(true) }
        func webView(_ view: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) { finish(false) }
        func webView(_ view: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) { finish(false) }
        func webViewWebContentProcessDidTerminate(_ view: WKWebView) {
            gone = true
            finish(false)
        }
    }
}

private struct DiagramsKey: EnvironmentKey {
    static let defaultValue: DiagramPainter? = nil
}

extension EnvironmentValues {
    /// Draws diagrams (`AppServices.diagrams`). Without it they stay as they are written.
    package var diagrams: DiagramPainter? {
        get { self[DiagramsKey.self] }
        set { self[DiagramsKey.self] = newValue }
    }
}

extension DiagramPainter.Picture {
    var image: NSImage? { NSImage(data: pdf) }

    /// As a picture file to show large, sharp when zoomed in as far as that goes.
    nonisolated func png() -> Data? {
        let scale = min(3, CGFloat(LargePicture.longest) / max(size.width, size.height))
        guard let image = NSImage(data: pdf),
              let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width * scale), pixelsHigh: Int(size.height * scale), bitsPerSample: 8, samplesPerPixel: 4,
                                            hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { return nil }
        bitmap.size = size
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
        image.draw(in: NSRect(origin: .zero, size: size))
        return bitmap.representation(using: .png, properties: [:])
    }
}

/// A Mermaid code block: the picture once it is drawn, and its source until then, where it cannot be drawn and where
/// the person asks for it.
struct DiagramBlock: View {
    let source: String
    @Environment(\.diagrams) private var painter
    @Environment(\.colorScheme) private var scheme
    @Environment(\.threadScroll) private var thread
    /// What was last drawn and from what, kept while it is drawn again in the other colors.
    @Local private var last: (source: String, picture: DiagramPainter.Picture)?
    @Local private var asWritten = false
    @Local private var place = Place()
    @Local private var probe = UUID()

    private static let inset: CGFloat = 12

    var body: some View {
        let dark = scheme == .dark
        let shown = painter?.drawn(source, dark: dark) ?? last.flatMap { $0.source == source ? $0.picture : nil }
        Group {
            if let shown, !asWritten, let image = shown.image {
                Image(nsImage: image).resizable().scaledToFit()
                    .frame(maxWidth: shown.size.width, alignment: .leading)
                    .showsLarge(.diagram(source), label: L.text("Mermaid 图")) { await Task.detached { shown.png() }.value }
                    .padding(Self.inset)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 14)
                    .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.control))
                    .overlay(RoundedRectangle(cornerRadius: Radius.control).strokeBorder(Color.line))
                    .overlay(alignment: .topTrailing) {
                        HStack(spacing: 6) {
                            WrittenIn(language: "mermaid")
                            CodeTools(text: source) { switcher(L.text("显示源码"), "curlybraces") }
                        }
                        .padding(6)
                    }
            } else {
                MarkdownCode(language: "mermaid", text: source) {
                    if shown != nil { switcher(L.text("显示图"), "point.3.connected.trianglepath.dotted") }
                }
            }
        }
        .background(Placed(place: place))
        .task(id: "\(dark)|\(source)") {
            guard let drawn = await painter?.draw(source, dark: dark), !Task.isCancelled else { return }
            if !asWritten, shown == nil, let view = place.view {
                let wide = min(drawn.size.width, view.bounds.width - 2 * Self.inset)
                thread?.grows(view, to: wide * drawn.size.height / drawn.size.width + 2 * Self.inset + 14)
            }
            last = (source, drawn)
        }
    }

    private func switcher(_ label: String, _ symbol: String) -> some View {
        let turn = { asWritten.toggle() }
        return IconButton(symbol: symbol, label: label, size: .small, action: turn).probedButton(label, id: probe, action: turn)
    }

    /// Where it is in the window, for the conversation it is in.
    private final class Place { weak var view: NSView? }

    private struct Placed: NSViewRepresentable {
        let place: Place
        func makeNSView(context: Context) -> NSView { NSView() }
        func updateNSView(_ view: NSView, context: Context) { place.view = view }
    }
}

/// Code as it is written, in its colors. What it is written in and what can be done with it have a line of their own over it;
/// without a language they are beside it: a long first line runs under neither.
struct MarkdownCode<Tools: View>: View {
    let language: String
    let text: String
    @ViewBuilder let tools: Tools

    var body: some View {
        Group {
            if language.isEmpty {
                HStack(alignment: .top, spacing: 0) { code.padding(.vertical, 12); buttons.padding(.trailing, 6).padding(.top, 6) }
            } else {
                VStack(alignment: .leading, spacing: 0) {
                    HStack(spacing: 6) {
                        WrittenIn(language: language)
                        Spacer(minLength: 0)
                        buttons
                    }
                    .padding(EdgeInsets(top: 4, leading: 12, bottom: 0, trailing: 6))
                    code.padding(EdgeInsets(top: 4, leading: 0, bottom: 12, trailing: 0))
                }
            }
        }
        .background(Color.dim.opacity(0.08), in: RoundedRectangle(cornerRadius: Radius.control))
    }

    private var code: some View {
        ScrollView(.horizontal) {
            CodeView(text: text, language: language).fixedSize().padding(.horizontal, 12)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var buttons: some View { CodeTools(text: text) { tools } }
}

private struct WrittenIn: View {
    let language: String
    var body: some View { Text(language).font(.fine).foregroundStyle(.secondary).lineLimit(1) }
}

/// What can be done with code, and with the picture of it.
struct CodeTools<Tools: View>: View {
    let text: String
    @ViewBuilder let tools: Tools
    @Environment(\.copy) private var copy

    var body: some View {
        HStack(spacing: 6) {
            tools
            IconButton(symbol: "doc.on.doc", label: L.text("复制代码"), size: .small) { copy(text) }
        }
    }
}
