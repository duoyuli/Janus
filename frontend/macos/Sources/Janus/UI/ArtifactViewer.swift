import AppKit
import SwiftUI
import WebKit

/// The card of a published version in the conversation, as the server words it (`ArtifactLine`):
/// what it is, its files and size, whether a newer version came since, and a button that opens it.
// @project-doc docs/domains/20261209-artifacts.md#artifact_card
struct ArtifactCard: View {
    let run: RunModel
    let card: ArtifactLine

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Image(systemName: "macwindow").foregroundStyle(.secondary)
                Text(verbatim: card.title).font(.callout.weight(.semibold)).lineLimit(2)
                Spacer(minLength: 8)
                Button(L.text("打开")) { ArtifactWindow.open(run: run, card: card) }
                    .buttonStyle(.primary)
            }
            if !card.description.isEmpty {
                Text(verbatim: card.description).font(.callout).foregroundStyle(.secondary).lineLimit(3)
            }
            HStack(spacing: 8) {
                Text(verbatim: card.meta).font(.caption).foregroundStyle(.secondary)
                if !card.status.isEmpty { Text(verbatim: card.status).font(.caption).foregroundStyle(Tone.amber.color) }
            }
        }
        .padding(12)
        .frame(maxWidth: ChatRhythm.reading, alignment: .leading)
        .background(Color.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Color.line))
    }
}

/// The windows of published pages, one per artifact: opening it again shows the version asked for.
/// Closing one lets its page go, so nothing of it keeps running.
// @project-doc docs/operations/20261206-security_network.md#artifacts
enum ArtifactWindow {
    struct Open {
        let window: NSWindow
        let viewer: ArtifactViewer
        let closing: NSObjectProtocol
    }

    @MainActor private(set) static var windows: [String: Open] = [:]

    @MainActor
    static func open(run: RunModel, card: ArtifactLine) {
        let key = "\(run.id)/\(card.artifact)"
        if let o = windows[key] {
            o.viewer.newest = max(o.viewer.newest, card.newest)
            o.viewer.version = card.version
            o.window.makeKeyAndOrderFront(nil)
            return
        }
        let viewer = ArtifactViewer(store: run.store, run: run.id, card: card)
        let w = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1040, height: 760), styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
        w.title = card.title
        w.isReleasedWhenClosed = false
        w.tabbingMode = .preferred
        w.contentView = NSHostingView(rootView: ArtifactView(viewer: viewer))
        w.setFrameAutosaveName("JanusArtifact")
        if windows.isEmpty { w.center() }
        let closing = NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: w, queue: .main) { _ in
            MainActor.assumeIsolated { close(key) }
        }
        windows[key] = Open(window: w, viewer: viewer, closing: closing)
        w.makeKeyAndOrderFront(nil)
    }

    @MainActor
    private static func close(_ key: String) {
        guard let o = windows.removeValue(forKey: key) else { return }
        NotificationCenter.default.removeObserver(o.closing)
        o.window.contentView = nil
    }
}

/// A published page with its versions above it and a box for notes on it below.
struct ArtifactView: View {
    @Bindable var viewer: ArtifactViewer

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Picker(L.text("版本"), selection: $viewer.version) {
                    ForEach(Array(1...max(viewer.newest, 1)), id: \.self) { n in
                        Text(n == viewer.newest ? L.text("v\(n)（最新）") : "v\(n)").tag(n)
                    }
                }
                .fixedSize()
                Text(L.text("页面里的脚本会运行，也可能访问网络")).font(.caption).foregroundStyle(.secondary)
                Spacer()
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            Divider()
            ZStack {
                ArtifactPage(viewer: viewer)
                if let failed = viewer.failed {
                    ProblemPage(problem: failed, store: viewer.store).background(.background)
                }
            }
            Divider()
            HStack(alignment: .bottom, spacing: 10) {
                TextField(L.text("写给 Agent 的意见，说明要怎么改"), text: $viewer.draft, axis: .vertical)
                    .lineLimit(1...5)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit { Task { await viewer.send() } }
                Button(L.text("发送")) { Task { await viewer.send() } }
                    .buttonStyle(.primary)
                    .disabled(viewer.sending || viewer.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            .padding(12)
            if let unsent = viewer.unsent {
                ProblemNote(problem: unsent, store: viewer.store).padding(.horizontal, 12).padding(.bottom, 8)
            }
            if !viewer.sent.isEmpty {
                Text(verbatim: viewer.sent).font(.caption).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 12).padding(.bottom, 8)
            }
        }
        .frame(minWidth: 520, minHeight: 420)
    }
}

/// The page itself, in a web view kept apart from everything else: its data is not kept, no
/// script reaches the app, and its address is `janus-artifact://v<n>/<path>`, whose files the app
/// reads from the service with its local token (`ArtifactFiles`). The page never holds the token
/// or reaches Janus as the app. Links that lead elsewhere open in the system browser.
struct ArtifactPage: NSViewRepresentable {
    let viewer: ArtifactViewer

    func makeCoordinator() -> ArtifactFiles { ArtifactFiles(viewer: viewer) }

    func makeNSView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.setURLSchemeHandler(context.coordinator, forURLScheme: ArtifactFiles.scheme)
        let web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = context.coordinator
        web.uiDelegate = context.coordinator
        context.coordinator.load(web)
        return web
    }

    func updateNSView(_ web: WKWebView, context: Context) {
        if context.coordinator.shown != viewer.version { context.coordinator.load(web) }
    }
}

/// Reads the files of the open artifact for its web view, and keeps the view on them.
@MainActor
final class ArtifactFiles: NSObject, WKURLSchemeHandler, WKNavigationDelegate, WKUIDelegate {
    static let scheme = "janus-artifact"
    let viewer: ArtifactViewer
    /// The version on screen.
    private(set) var shown = 0
    /// Requests still being read; one the web view stopped must not be answered.
    private var reading: Set<ObjectIdentifier> = []

    init(viewer: ArtifactViewer) { self.viewer = viewer }

    func load(_ web: WKWebView) {
        shown = viewer.version
        viewer.failed = nil
        viewer.pageText = ""
        web.load(URLRequest(url: URL(string: "\(Self.scheme)://v\(shown)/index.html")!))
    }

    func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
        let id = ObjectIdentifier(task)
        guard let url = task.request.url, let host = url.host(), let version = Int(host.dropFirst()), host.hasPrefix("v") else {
            task.didFailWithError(URLError(.badURL))
            return
        }
        let path = url.pathComponents.filter { $0 != "/" }.map(API.q).joined(separator: "/")
        reading.insert(id)
        Task { @MainActor in
            do {
                let (data, type) = try await viewer.file(version: version, path: path.isEmpty ? "index.html" : path)
                guard reading.remove(id) != nil else { return }
                let resp = HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": type])!
                task.didReceive(resp)
                task.didReceive(data)
                task.didFinish()
            } catch {
                guard reading.remove(id) != nil else { return }
                if url.lastPathComponent == "index.html" { viewer.failed = Problem.of(error).within(L.text("打不开这个页面")) }
                task.didFailWithError(error)
            }
        }
    }

    func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {
        reading.remove(ObjectIdentifier(task))
    }

    /// The page's own files stay in the view, and so does what it embeds; a link to anywhere else
    /// opens in the system browser.
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let url = action.request.url else { return .cancel }
        if url.scheme == Self.scheme || action.targetFrame?.isMainFrame == false { return .allow }
        if ["http", "https", "mailto"].contains(url.scheme ?? "") { NSWorkspace.shared.open(url) }
        return .cancel
    }

    /// A new window the page opens goes to the system browser.
    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
                 windowFeatures: WKWindowFeatures) -> WKWebView? {
        if let url = action.request.url, ["http", "https"].contains(url.scheme ?? "") { NSWorkspace.shared.open(url) }
        return nil
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard Snapshots.active else { return }
        webView.evaluateJavaScript("document.body ? document.body.innerText : ''") { [viewer] text, _ in
            MainActor.assumeIsolated { viewer.pageText = text as? String ?? "" }
        }
    }
}
