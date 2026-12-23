import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusPlatform
@testable import JanusSettings
@testable import JanusShell
@testable import JanusState
@testable import JanusSteward
@testable import JanusWire
import SwiftUI
import Testing

/// A consolidation page as it is built: its heading, what the consolidation came to (a `Note` whose
/// text sizes to its content) and the conversation, which takes the rest.
@MainActor private func consolidationLike(_ summary: String) -> some View {
    VStack(alignment: .leading, spacing: 14) {
        Text(verbatim: "整理项目记忆").font(.title3)
        Note(text: summary, tone: .green)
        ScrollView { Text(verbatim: summary) }
            .frame(maxHeight: .infinity)
    }
    .padding(20)
}

/// The summary a consolidation that changed nothing wrote, with a run of characters that cannot
/// break, a path and JSON in it.
private let longSummary = "整理完了：改了 0 条，删了 0 条。这次没有改动：项目记忆仍为空（0 条）。没有可合并、改正或删除的记忆；"
    + String(repeating: "x", count: 160) + " /Users/someone/projects/a/very/long/path/that/goes/on/and/on/and/on.swift "
    + #"{"memories": [], "consolidation": {"running": null, "last": null, "deliveredSince": 0, "canStart": false}}"#

/// The window asks the page in its detail column for its smallest size at zero width: the page
/// answers zero, so text that sizes to its content (one character a line at that width) does not
/// become the window's minimum height. It did, and the page and the sidebar were laid out taller
/// than the window and centred: the page's title, its composer and the sidebar's rows went out
/// of view (a consolidation's summary did it).
@Test @MainActor func aPageDoesNotSetTheWindowsMinimumSize() {
    let page = NSHostingController(rootView: consolidationLike(longSummary).detailPage())
    let least = page.sizeThatFits(in: .zero)
    #expect(least.height == 0 && least.width == 0, "the page in the detail column answers zero (\(least))")
    // The trap it guards against: the same page filling the column without it asks for a height
    // far past any window (if this stops holding, the test above no longer shows anything).
    let bare = NSHostingController(rootView: consolidationLike(longSummary).frame(maxWidth: .infinity, maxHeight: .infinity))
    #expect(bare.sizeThatFits(in: .zero).height > 2000, "text that sizes to its content is one character a line at zero width")
}

/// In the window's own column the page still fills it, at any width, and its long lines wrap
/// within it: nothing in it is wider than the column.
@Test @MainActor func aPageFillsItsColumnAndWrapsWithinIt() {
    let page = NSHostingController(rootView: consolidationLike(longSummary).detailPage())
    for size in [CGSize(width: 760, height: 600), CGSize(width: 1180, height: 900)] {
        #expect(page.sizeThatFits(in: size) == size, "the page takes the column it is given (\(size))")
    }
    let note = NSHostingController(rootView: Note(text: longSummary, tone: .green))
    let fitted = note.sizeThatFits(in: CGSize(width: 500, height: 100_000))
    #expect(fitted.width <= 500.5 && fitted.height < 400, "the note wraps within its width (\(fitted))")
}

// Every view that roots a window, a sheet or a popover is measured the way its window works out its
// smallest size: with nothing proposed. Text that sizes to its content stands one character a line
// there, so a root that leaves its smallest size to its content makes the window that tall
// (docs/architecture/20261206-macos_ui_conventions.md#constraints). Where these roots may be made is
// checked against the source by `windowRootsAreMadeInOnePlace` (Tests/JanusSourceTests/ConventionTests.swift).

/// The main window at its smallest: every page and pane laid out in it must fit there.
private let smallestWindow = CGSize(width: 980, height: 640)

@MainActor private func smallest(_ view: some View) -> CGSize {
    NSHostingController(rootView: view).sizeThatFits(in: .zero)
}


/// A window's root says its smallest size, whatever is in it: the main window's and those of
/// `AppWindows` (documents, diffs under review).
@Test @MainActor func aWindowsSmallestSizeIsItsOwn() {
    let least = CGSize(width: 480, height: 360)
    #expect(smallest(consolidationLike(longSummary).windowRoot(least: least)) == least)
}

/// The settings fill the main window: at its smallest, each page fits in it rather than making it
/// taller, the digital employees and the presets alike.
@Test @MainActor func everySettingsPaneFitsTheSmallestWindow() {
    let stores = AppStores.forTests()
    let s = stores.root
    let agents = stores.agents
    let steward = stores.steward
    for tab in AppStore.SettingsTab.allCases {
        s.openSettings(tab)
        let size = NSHostingController(rootView: SettingsView(store: s, agents: agents, hostEnv: stores.hostEnv, library: stores.library) { StewardSettingsView(store: s, steward: steward) }).sizeThatFits(in: smallestWindow)
        #expect(size == smallestWindow, "settings: \(tab): \(size)")
    }
    for people in [AppStore.PeoplePane.employees, .presets] {
        s.settingsPeople = people
        s.openSettings(.employees)
        let size = NSHostingController(rootView: SettingsView(store: s, agents: agents, hostEnv: stores.hostEnv, library: stores.library) { EmptyView() }).sizeThatFits(in: smallestWindow)
        #expect(size == smallestWindow, "settings: \(people): \(size)")
    }
}

/// A popover is as wide as `PopoverBody` says, and its text wraps within it.
@Test @MainActor func aPopoverIsAsWideAsItsBody() {
    for width in [Popover.width, Popover.wide, Popover.table] {
        let size = smallest(PopoverBody(width: width) { Note(text: longSummary, tone: .green) })
        #expect(size.width == width && size.height < smallestWindow.height, "\(width): \(size)")
    }
}

/// Every kind of form sheet. The switch has no default: a new kind does not compile here until it is
/// named, and `everySheetFitsTheSmallestWindow` fails until it has a sample.
private enum SheetKind: CaseIterable {
    case guide, newProject, project, sharedContext, preset, loop, memory, employee, agent, skill, mcp, proposal
    case followUpSend, wikiPage, connect, goal, whatsNew
}

private func kind(_ sheet: AppSheet) -> SheetKind {
    switch sheet {
    case .guide: .guide
    case .newProject: .newProject
    case .project: .project
    case .sharedContext: .sharedContext
    case .preset: .preset
    case .loop: .loop
    case .memory: .memory
    case .employee: .employee
    case .agent: .agent
    case .skill: .skill
    case .mcp: .mcp
    case .proposal: .proposal
    case .followUpSend: .followUpSend
    case .wikiPage: .wikiPage
    case .connect: .connect
    case .goal: .goal
    case .whatsNew: .whatsNew
    }
}

/// A sample of every form sheet, with long words wherever it shows what it was opened on.
@MainActor func everySheet(_ s: AppStore) -> [AppSheet] {
    let long = JSON(longSummary)
    let record: JSON = ["id": long, "name": long, "title": long, "text": long, "summary": long, "body": long,
                        "source": long, "at": long, "path": long, "project": "p1", "sharedContext": long, "who": ["preset": "d1"], "whoName": long]
    s.projects = [Project(["id": "p1", "name": long, "path": long])]
    let crew = Crew(["lead": ["agent": "a"], "seats": [["agent": "a"], ["agent": "b"]]])
    let proposal = AppStore.ProposalSheet(chat: "c", proposal: Proposal(["proposal": 1, "employees": [["n": "1", "name": long, "duty": long, "prompt": long]]])!, agent: "a")
    let run = RecordModel(id: "r", owner: .run, store: s)
    run.show(view: Served.Record(["run": ["goal": long]]))
    return [
        .guide, .newProject, .project(Project(record)), .sharedContext(SharedContextDraft(project: "p1", text: longSummary)),
        .preset(PresetDraft(id: "d1", name: longSummary, crew: crew)), .loop(record), .memory(record), .employee(record), .agent(record), .skill(record),
        .mcp(.init(edit: McpEdit(["draft": record, "line": long, "text": long]), item: record, note: longSummary)), .proposal(proposal),
        .followUpSend(FollowUpSend(id: "f1", project: longSummary, who: .preset(longSummary), goal: longSummary)), .wikiPage(record),
        .connect(StewardConnect(preset: ["preset": "github", "title": long, "lead": long, "steps": [["key": "about"], ["key": "login"]]])), .goal(run),
        .whatsNew(WhatsNew([VersionNotes(version: "2026.12.24-rc.1", notes: "- 改进：\(longSummary)", page: URL(string: "https://example.com")), VersionNotes(version: "2026.12.23", notes: longSummary)])),
    ]
}

/// Every form sheet, with long words in it, fits over the main window at its smallest: its root gives
/// its form a width before anything measures it.
@Test @MainActor func everySheetFitsTheSmallestWindow() {
    let stores = AppStores.forTests()
    let s = stores.root
    let sheets = everySheet(s)
    #expect(Set(sheets.map(kind)) == Set(SheetKind.allCases), "a sample of every kind of sheet")
    for sheet in sheets {
        // Each shows as it is opened: the sheets that read what is open from the store find it there.
        s.show(sheet)
        let size = smallest(SheetRouter(stores: stores, sheet: sheet))
        #expect(size.width > 0 && size.width <= smallestWindow.width && size.height <= smallestWindow.height, "\(sheet.id): \(size)")
    }
    let review = smallest(MacPermissionReview(permissions: MacPermissions(installation: .init(bundleID: "local.janus.test", requirement: ""),
        system: .init(allowed: { _ in false }, requestScreen: { false }, openSettings: { _ in true }, revealApp: {}, relaunch: {}))))
    #expect(review.width <= smallestWindow.width && review.height <= smallestWindow.height, "the permissions review: \(review)")
}

/// The sidebar column, measured at zero width like the detail column, with long names in it.
@Test @MainActor func theSidebarDoesNotSetTheWindowsMinimumSize() {
    let stores = AppStores.forTests()
    stores.root.projects = [Project(["id": "p1", "name": JSON(longSummary), "path": JSON("/" + longSummary)])]
    #expect(smallest(Sidebar(stores: stores)).height <= smallestWindow.height)
}

/// The sidebar is as wide as the person made it, within its bounds and never past what the page
/// beside it needs; a wider window gives it back the width it had.
@Test @MainActor func theSidebarIsAsWideAsItWasMade() {
    let key = "janus.sidebarWidth", kept = UserDefaults.janus.object(forKey: key)
    defer { UserDefaults.janus.set(kept, forKey: key) }
    let side = AppStores.forTests().sidebar
    side.window = 1320
    side.resize(to: 420)
    #expect(side.shownWidth == 420 && AppStores.forTests().sidebar.width == 420, "kept for the next launch")
    side.window = 980
    #expect(side.shownWidth == 340 && side.width == 420, "a narrow window leaves it less, and does not forget")
    side.resize(to: 100)
    #expect(side.shownWidth == SidebarModel.widths.lowerBound)
    side.window = 3000
    side.resize(to: 2000)
    #expect(side.shownWidth == SidebarModel.widths.upperBound)
}

/// Dragging the sidebar's edge resizes it with the pointer; a double click puts its usual width back.
@Test @MainActor func theSidebarFollowsItsEdge() throws {
    let key = "janus.sidebarWidth", kept = UserDefaults.janus.object(forKey: key)
    defer { UserDefaults.janus.set(kept, forKey: key) }
    let stores = AppStores.forTests()
    stores.sidebar.width = SidebarModel.usualWidth
    let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 1320, height: 700), styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.contentView = NSHostingView(rootView: HStack(spacing: 0) { Sidebar(stores: stores); Color.clear })
    window.contentView?.layoutSubtreeIfNeeded()
    func event(_ type: NSEvent.EventType, _ x: CGFloat, clicks: Int = 1) throws -> NSEvent {
        try #require(NSEvent.mouseEvent(with: type, location: CGPoint(x: x, y: 300), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                        windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1))
    }
    // What a press there lands on, as the window finds it.
    func edge(_ x: CGFloat) throws -> NSView {
        window.contentView?.layoutSubtreeIfNeeded()
        return try #require(window.contentView?.hitTest(CGPoint(x: x, y: 300)))
    }
    let pressed = try edge(264)
    pressed.mouseDown(with: try event(.leftMouseDown, 264))
    for x in stride(from: CGFloat(284), through: 364, by: 20) { pressed.mouseDragged(with: try event(.leftMouseDragged, x)) }
    pressed.mouseUp(with: try event(.leftMouseUp, 364))
    #expect(stores.sidebar.shownWidth == SidebarModel.usualWidth + 100)
    try edge(364).mouseDown(with: try event(.leftMouseDown, 364, clicks: 2))
    #expect(stores.sidebar.shownWidth == SidebarModel.usualWidth)
}

/// The panel beside a conversation gives the page back when it closes: opened again, it is beside
/// the conversation.
@Test @MainActor func aPanelClosedIsNoLongerFull() {
    let store = AppStores.forTests().root
    store.stewardTab = .wiki
    store.stewardPanelFull = true
    store.stewardTab = .briefs
    #expect(store.stewardPanelFull, "another tab keeps it")
    store.stewardTab = nil
    #expect(!store.stewardPanelFull)
}

/// A title is being renamed only while the cursor is in it. A press elsewhere ends that: with
/// nothing changed the press goes on to what it was on; with a changed title it stops there, and
/// the person is asked whether to keep it.
@Test(arguments: [(String?.none, true), ("新名字", true), ("新名字", false)])
@MainActor func aPressElsewhereEndsRenaming(typed: String?, keep: Bool) async throws {
    var kept: String?, ended = 0, asked = 0
    let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 400, height: 200), styleMask: [.titled], backing: .buffered, defer: false)
    let host = NSHostingView(rootView: RenameField(title: "旧名字", ask: { _ in asked += 1; return keep }, commit: { kept = $0; ended += 1 }, cancel: { ended += 1 })
        .frame(width: 200).frame(width: 400, height: 200))
    window.contentView = host
    host.layoutSubtreeIfNeeded()
    func first<V: NSView>(_ type: V.Type, in view: NSView) -> V? { view as? V ?? view.subviews.lazy.compactMap { first(type, in: $0) }.first }
    let field = try #require(first(NSTextField.self, in: host)), listener = try #require(first(PressElsewhere.Listener.self, in: host))
    window.makeFirstResponder(field)
    let editor = try #require(window.firstResponder as? NSTextView)
    if let typed { editor.string = typed }
    func press(_ x: CGFloat, _ y: CGFloat) throws -> Bool {
        listener.takes(try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: CGPoint(x: x, y: y), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                                       windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
    }
    #expect(try !press(200, 100), "a press in the field moves its cursor")
    #expect(ended == 0)
    #expect(try press(20, 20) == (typed != nil))
    for _ in 0..<100 where ended == 0 { try await Task.sleep(for: .milliseconds(10)) }
    #expect(ended == 1)
    #expect(asked == (typed == nil ? 0 : 1))
    #expect(kept == (keep ? typed : nil))
}

/// 170 records, a page at a time by the cursor given.
private final class ManyRecords: ServedReplay, @unchecked Sendable {
    func answer(_ path: String) -> JSON {
        let query = URLComponents(string: path)?.queryItems ?? []
        let value = { (name: String) in query.first { $0.name == name }?.value.flatMap { Int($0) } }
        let from = value("cursor") ?? 0, to = min(170, from + (value("limit") ?? 50))
        return ["records": .array((from..<to).map { ["id": JSON("r\($0)"), "title": "修复导出", "owner": "run"] }), "next": to < 170 ? JSON("\(to)") : .null]
    }
    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}

/// A project's page reads its records on each time its end is scrolled to, page after page until all
/// are in, and none before that.
@Test @MainActor func aProjectsRecordsAreReadToTheEnd() async throws {
    let store = AppStores.forTests(API(replay: ManyRecords())).root
    let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 1000, height: 600), styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.contentView = NSHostingView(rootView: ScrollPage {
        AdaptiveColumns(side: 334, minMain: 460, spacing: 40) {
            RecordsPart(store: store, list: "/api/records?project=p", split: true)
            Color.clear.frame(height: 10)
        }
    })
    func scroller(_ view: NSView?) -> NSScrollView? { (view as? NSScrollView) ?? view?.subviews.lazy.compactMap(scroller).first }
    func height() -> CGFloat { window.contentView?.layoutSubtreeIfNeeded(); return scroller(window.contentView)?.documentView?.frame.height ?? 0 }
    func settle() async throws {
        for _ in 0..<20 { window.contentView?.layoutSubtreeIfNeeded(); try await Task.sleep(for: .milliseconds(10)) }
    }
    try await settle()
    let first = height()
    #expect(first > 600, "the first page is in")
    var heights = [first]
    for _ in 0..<8 {
        let scroll = try #require(scroller(window.contentView)), doc = try #require(scroll.documentView)
        doc.scroll(CGPoint(x: 0, y: doc.isFlipped ? doc.frame.height : 0))
        try await settle()
        heights.append(height())
    }
    #expect(heights.last! > first * 3, "all 170 of them: \(heights)")
}
