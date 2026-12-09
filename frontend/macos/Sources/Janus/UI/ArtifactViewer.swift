import AppKit
import SwiftUI
import WebKit

/// The card of a published version in the conversation, as the server words it (`ArtifactLine`):
/// what it is, its files and size, whether a newer version came since; 「打开」 opens it in the
/// browser, 「写意见」 in the app's window with the box for notes.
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
                Button(L.text("写意见")) { ArtifactWindow.open(run: run, card: card) }
                Button(L.text("打开")) { Task { await run.store.openArtifact(run: run.id, artifact: card.artifact, version: card.version) } }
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

/// The page itself, at the address the browser opens too, in a web view kept apart from everything
/// else: its data is not kept and no script reaches the app. Links that lead out of the version
/// open in the system browser.
struct ArtifactPage: NSViewRepresentable {
    let viewer: ArtifactViewer

    func makeCoordinator() -> ArtifactPageKeeper { ArtifactPageKeeper(viewer: viewer) }

    func makeNSView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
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

/// Loads the version on screen into the web view, and keeps the view on it.
@MainActor
final class ArtifactPageKeeper: NSObject, WKNavigationDelegate, WKUIDelegate {
    let viewer: ArtifactViewer
    /// The version on screen.
    private(set) var shown = 0
    /// The folder of the version on screen: what is under it stays in the view.
    private var folder = ""

    init(viewer: ArtifactViewer) { self.viewer = viewer }

    func load(_ web: WKWebView) {
        shown = viewer.version
        viewer.failed = nil
        viewer.pageText = ""
        let version = shown
        Task { @MainActor in
            do {
                let url = try await viewer.link(version: version)
                guard version == shown else { return }
                folder = url.deletingLastPathComponent().absoluteString
                web.load(URLRequest(url: url))
            } catch {
                viewer.failed = Problem.of(error).within(L.text("打不开这个页面"))
            }
        }
    }

    /// The page's own files stay in the view, and so does what it embeds; a link to anywhere else
    /// opens in the system browser.
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let url = action.request.url else { return .cancel }
        if (!folder.isEmpty && url.absoluteString.hasPrefix(folder)) || action.targetFrame?.isMainFrame == false { return .allow }
        if ["http", "https", "mailto"].contains(url.scheme ?? "") { NSWorkspace.shared.open(url) }
        return .cancel
    }

    /// A new window the page opens goes to the system browser.
    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
                 windowFeatures: WKWindowFeatures) -> WKWebView? {
        if let url = action.request.url, ["http", "https"].contains(url.scheme ?? "") { NSWorkspace.shared.open(url) }
        return nil
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        viewer.failed = Problem.of(error).within(L.text("打不开这个页面"))
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard Snapshots.active else { return }
        webView.evaluateJavaScript("document.body ? document.body.innerText : ''") { [viewer] text, _ in
            MainActor.assumeIsolated { viewer.pageText = text as? String ?? "" }
        }
    }
}
