import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// Where a document window reads its file. A run's documents and what they link to, and an
/// runtime's log, come from the service (`GET /api/runs/{id}/doc` or `/api/solos/{id}/doc`, `/doc/asset`,
/// `/api/runtimes/{id}/log`), as any client reads them; only a file the person picked on this Mac
/// is read from the disk.
enum DocSource {
    /// One of the run's Markdown documents or outputs (`base`: the run's or Solo's API path).
    case run(API, base: String)
    /// A file a run's document links to (`doc`).
    case linked(API, base: String, doc: String)
    /// A runtime's install log (`path` is only its name for the window).
    case runtimeLog(API, id: String)
    /// A skill's SKILL.md in the resource library, read only (`id` is the item's).
    case skill(API, id: String)
    /// A file the person chose on this Mac.
    case local

    /// What reads `path` from this source.
    func read(_ path: String) async throws -> String {
        switch self {
        case .run(let api, let base): return try await api.text("\(base)/doc?path=\(API.q(path))")
        case .linked(let api, let base, let doc): return try await api.text("\(base)/doc/asset?doc=\(API.q(doc))&path=\(API.q(path))")
        case .runtimeLog(let api, let id): return try await api.text("/api/runtimes/\(API.q(id))/log")
        case .skill(let api, let id): return try await Library.skillText(api, id: id)
        case .local: return try String(contentsOfFile: path, encoding: .utf8)
        }
    }

    /// Where a link in document `doc` read from here leads: the same run, through the document.
    func linked(from doc: String) -> DocSource {
        switch self {
        case .run(let api, let base), .linked(let api, let base, _): return .linked(api, base: base, doc: doc)
        case .runtimeLog, .skill, .local: return .local
        }
    }

    /// The pictures a document read from here shows, by their path, read the same way.
    func image(doc: String) -> (@Sendable (String) async -> Data?)? {
        switch self {
        case .run(let api, let base), .linked(let api, let base, _):
            return { path in try? await api.data("\(base)/doc/asset?doc=\(API.q(doc))&path=\(API.q(path))") }
        case .runtimeLog, .skill, .local: return nil
        }
    }
}

/// A window showing a file a run's members produced: an output, a deliverable, a document an agent
/// wrote. Markdown is rendered; everything else is shown as text. One window per file: opening
/// it again brings that window forward and reads the file again.
// @project-doc docs/architecture/20261206-macos_screens.md#markdown_viewer
enum DocumentWindow {
    @MainActor private static var windows: [String: NSWindow] = [:]

    @MainActor
    static func open(run: RunModel, path: String, title: String) { open(run.store, path: path, title: title, source: .run(run.api, base: run.base)) }

    /// A library skill's SKILL.md, read only.
    @MainActor
    static func openSkill(_ store: AppStore, id: String, name: String) { open(store, path: "library/\(name)/SKILL.md", title: "\(name) · SKILL.md", source: .skill(store.api, id: id)) }

    @MainActor
    static func open(_ store: AppStore, path: String, title: String? = nil, source: DocSource = .local) {
        let view = LargeImages(store: store) { DocumentFileView(store: store, from: source, path: path) }
        if let w = windows[path] {
            w.contentView = NSHostingView(rootView: view)
            w.makeKeyAndOrderFront(nil)
            return
        }
        let w = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 880, height: 720), styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
        w.title = title ?? (path as NSString).lastPathComponent
        w.representedURL = URL(fileURLWithPath: path)
        w.isReleasedWhenClosed = false
        w.tabbingMode = .preferred
        w.contentView = NSHostingView(rootView: view)
        w.setFrameAutosaveName("JanusDocument")
        if windows.isEmpty { w.center() }
        windows[path] = w
        // Closed, the window is kept for the next open, but not its pages: what they hold goes,
        // and a picture shown large over it closes with it (its thumbnail leaves the screen).
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: w, queue: .main) { _ in
            MainActor.assumeIsolated { w.contentView = nil }
        }
        w.makeKeyAndOrderFront(nil)
    }

    /// File > 打开 Markdown 文件…
    @MainActor
    static func choose(_ store: AppStore) {
        let p = NSOpenPanel()
        p.allowedContentTypes = [UTType(filenameExtension: "md"), UTType(filenameExtension: "markdown"), .plainText].compactMap { $0 }
        p.allowsMultipleSelection = true
        p.canChooseDirectories = false
        guard p.runModal() == .OK else { return }
        for u in p.urls { open(store, path: u.path) }
    }
}

struct DocumentFileView: View {
    let store: AppStore
    /// Where the file is read from.
    let from: DocSource
    let path: String
    @Local private var text: Loadable<String> = .loading
    @Local private var source = false
    @Local private var generation = 0

    private var markdown: Bool { DocLinks.isMarkdown(path) }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Text(L.tilde(path)).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle).help(path)
                Spacer()
                if markdown {
                    Picker(L.text("显示"), selection: $source) {
                        Text(L.text("预览")).tag(false)
                        Text(L.text("源文本")).tag(true)
                    }
                    .pickerStyle(.segmented).labelsHidden().fixedSize()
                    .help(L.text("在渲染后的文档和 Markdown 源文本之间切换"))
                }
                Button { generation += 1 } label: { Label(L.text("重新读取"), systemImage: "arrow.clockwise") }
                    .labelStyle(.iconOnly).help(L.text("重新读取文件（Agent 可能还在修改它）"))
                MoreMenu(label: L.text("复制、在 Finder 中显示或用其他应用打开")) {
                    Button(L.text("复制内容")) { copyText(text.value ?? "") }.disabled(text.value == nil)
                    Button(L.text("复制路径")) { copyText(path) }
                    Divider()
                    Button(L.text("在 Finder 中显示")) { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)]) }
                    Button(L.text("用默认应用打开")) { NSWorkspace.shared.open(URL(fileURLWithPath: path)) }
                }
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            Divider()
            LoadableView(state: text, store: store, retry: { generation += 1 }) { text in
                if markdown && !source {
                    MarkdownDocumentView(store: store, text: text, file: URL(fileURLWithPath: path), source: from)
                } else {
                    ScrollView([.vertical, .horizontal]) {
                        Text(text).font(.system(size: 12, design: .monospaced)).textSelection(.enabled).padding(12).frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
        }
        .frame(minWidth: 480, minHeight: 360)
        .task(id: generation) { await load() }
    }

    private func load() async {
        if let read = await Loadable.read(L.text("读取文件失败"), { try await from.read(path) }) { text = read }
    }
}

/// Links in rendered Markdown and in agent prose: a local Markdown file opens in Janus, a
/// `#heading` in the same document scrolls to it, anything else goes to the system.
enum DocLinks {
    /// A Markdown file, by its name: rendered rather than shown as text.
    static func isMarkdown(_ path: String) -> Bool {
        ["md", "markdown"].contains((path as NSString).pathExtension.lowercased())
    }

    /// A link clicked in a document (`doc`, read from `source`) or in a run's prose (`source` the
    /// run): another Markdown file opens in Janus, read the same way.
    @MainActor
    static func handle(_ url: URL, store: AppStore, from doc: URL? = nil, source: DocSource = .local, scrollTo: ((String) -> Void)? = nil) -> OpenURLAction.Result {
        let url = url.absoluteURL
        guard url.isFileURL else { return .systemAction }
        let path = url.standardizedFileURL.path
        if let f = url.fragment(percentEncoded: false), !f.isEmpty, let doc, path == doc.standardizedFileURL.path {
            scrollTo?(MDDoc.slug(f))
            return .handled
        }
        if isMarkdown(path) {
            DocumentWindow.open(store, path: path, source: doc.map { source.linked(from: $0.path) } ?? source)
            return .handled
        }
        if FileManager.default.fileExists(atPath: path) {
            NSWorkspace.shared.open(URL(fileURLWithPath: path))
            return .handled
        }
        return .discarded
    }
}

/// A Markdown document laid out for reading.
struct MarkdownDocumentView: View {
    let store: AppStore
    let nodes: [MDDoc.Node]
    let file: URL?
    let source: DocSource

    init(store: AppStore, text: String, file: URL?, source: DocSource = .local) {
        self.store = store
        nodes = MDDoc.parse(text)
        self.file = file
        self.source = source
    }

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                MDBlocks(nodes: nodes, base: file, style: .document)
                    .padding(.horizontal, 32).padding(.vertical, 24)
                    .frame(maxWidth: 880, alignment: .leading)
                    .frame(maxWidth: .infinity)
                    .textSelection(.enabled)
            }
            .environment(\.openURL, OpenURLAction { url in
                DocLinks.handle(url, store: store, from: file, source: source) { id in withAnimation { proxy.scrollTo(id, anchor: .top) } }
            })
            .environment(\.docImages, file.flatMap { source.image(doc: $0.path) })
        }
        .background(Color.card)
    }
}
