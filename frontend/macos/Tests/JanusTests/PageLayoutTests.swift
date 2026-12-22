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
    case guide, team, sharedContext, loop, memory, employee, agent, skill, mcp, proposal
    case stewardDraft, stewardPlan, followUpSend, wikiPage, connect
}

private func kind(_ sheet: AppSheet) -> SheetKind {
    switch sheet {
    case .guide: .guide
    case .team: .team
    case .sharedContext: .sharedContext
    case .loop: .loop
    case .memory: .memory
    case .employee: .employee
    case .agent: .agent
    case .skill: .skill
    case .mcp: .mcp
    case .proposal: .proposal
    case .stewardDraft: .stewardDraft
    case .stewardPlan: .stewardPlan
    case .followUpSend: .followUpSend
    case .wikiPage: .wikiPage
    case .connect: .connect
    }
}

/// Every form sheet, with long words wherever it shows what it was opened on, fits over the main
/// window at its smallest: its root gives its form a width before anything measures it.
@Test @MainActor func everySheetFitsTheSmallestWindow() {
    let stores = AppStores.forTests()
    let s = stores.root
    let steward = stores.steward
    let long = JSON(longSummary)
    let record: JSON = ["id": long, "name": long, "title": long, "text": long, "summary": long, "body": long,
                        "source": long, "at": long, "path": long, "team": "t1"]
    steward.read = .loaded([
        "teams": ["drafts": [["id": "d1", "sheetTitle": long, "at": long, "goal": long]]],
        "today": ["tidyPlans": [["id": "p1", "title": long, "source": long, "at": long]]],
    ])
    let proposal = AppStore.ProposalSheet(chat: "c", proposal: Proposal(["proposal": 1, "employees": [["n": "1", "name": long, "duty": long, "prompt": long]]])!, agent: "a")
    let sheets: [AppSheet] = [
        .guide, .team(record), .sharedContext(record), .loop(record), .memory(record), .employee(record), .agent(record), .skill(record),
        .mcp(.init(edit: McpEdit(["draft": record, "line": long, "text": long]), item: record, note: longSummary)), .proposal(proposal),
        .stewardDraft("d1"), .stewardDraft("gone"), .stewardPlan("p1"), .stewardPlan("gone"),
        .followUpSend(FollowUpSend(id: "f1", to: .team(id: "t1", name: longSummary), goal: longSummary)), .wikiPage(record),
        .connect(StewardConnect(preset: ["preset": "github", "title": long, "lead": long, "steps": [["key": "about"], ["key": "login"]]])),
    ]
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
    let s = stores.root
    let teams = stores.teams
    let chats = stores.chats
    let steward = stores.steward
    s.teams = [Team(["id": "t1", "name": JSON(longSummary), "path": JSON("/" + longSummary)])]
    #expect(smallest(Sidebar(store: s, teams: teams, library: stores.library, loops: stores.loops, chats: chats, steward: steward)).height <= smallestWindow.height)
}
