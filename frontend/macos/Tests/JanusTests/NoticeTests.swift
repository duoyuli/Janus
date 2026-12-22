import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusDriver
@testable import JanusProjects
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

/// What the app tells over what the person is doing (`WindowNotices`, `SheetLayout`): seen where they
/// are, and closed whenever it is seen. The store's API points at a closed port.
@MainActor
struct NoticeTests {
    private let refused = APIError(status: 400, message: "先起个名字")

    /// What fails in a sheet shows in that sheet, not behind it, and goes with it; what the window
    /// showed before waits there.
    @Test func aFailureInASheetShowsInIt() {
        let s = AppStores.forTests().root
        s.fail(refused, context: "改时区失败")
        #expect(!s.covered && s.problems.count == 1 && s.sheetProblems.isEmpty)
        s.show(.newProject)
        #expect(s.covered && s.sheetProblems.isEmpty, "what happened before is not the sheet's")
        s.fail(refused)
        #expect(s.sheetProblems.map(\.title) == ["先起个名字"])
        s.fail(APIError(status: 400, message: "文件夹不在了"))
        #expect(s.sheetProblems.map(\.title) == ["文件夹不在了"], "the last try is what counts")
        s.dismissProblem(s.sheetProblems[0].id)
        #expect(s.sheetProblems.isEmpty && s.problems.count == 1)
        s.fail(refused)
        s.closeSheet()
        #expect(!s.covered && s.problems.map(\.context) == ["改时区失败"], "the sheet's went with it")
    }

    /// A read that failed while a sheet was open is not the sheet's own: it shows in the window after.
    @Test func aReadThatFailedUnderASheetShowsAfterIt() {
        let s = AppStores.forTests().root
        s.show(.newProject)
        s.fail(refused, context: "读取侧栏失败", reading: "sidebar")
        #expect(s.sheetProblems.count == 1)
        s.closeSheet()
        #expect(s.problems.map(\.context) == ["读取侧栏失败"])
    }

    /// The server's news reads the same things again and again: a failure the person closed does not
    /// come back with each, until the read works; and it goes by itself when it does.
    @Test func aReadsFailureOnceClosedStaysAway() {
        let s = AppStores.forTests().root
        func fails(_ error: APIError) { s.fail(error, context: "读取侧栏失败", reading: "sidebar") }
        fails(refused)
        let shown = s.problems[0].id
        fails(refused)
        #expect(s.problems.map(\.id) == [shown], "the card under the pointer is the same one")
        s.dismissProblem(shown)
        fails(refused)
        #expect(s.problems.isEmpty)
        fails(APIError(status: 500, message: "数据库坏了"))
        #expect(s.problems.map(\.title) == ["数据库坏了"], "something else is said")
        s.readWorked("sidebar")
        #expect(s.problems.isEmpty, "it worked: nothing to close")
        fails(refused)
        #expect(s.problems.count == 1)
    }

    /// The service gone is said once and can be closed until it is back; what the person asks for
    /// meanwhile is answered.
    @Test func theServiceGoneCanBeClosed() async {
        let s = AppStores.forTests().root
        s.serviceLostAt = Date()
        #expect(s.serviceLostShown != nil)
        s.closeServiceLost()
        #expect(s.serviceLostShown == nil && s.serviceLostAt != nil)
        await s.loadRuns()
        #expect(s.problems.isEmpty, "a read says nothing of its own")
        await s.setTimeZone("Asia/Tokyo")
        #expect(s.problems.map(\.context) == [L.text("改时区失败")])
        s.serviceLostAt = nil
        s.serviceLostAt = Date()
        #expect(s.serviceLostShown != nil, "gone again is said again")
    }

    /// Whichever sheet is open, a failure in it, a notice and the service gone each show a × there.
    @Test func everySheetShowsAndClosesWhatWentWrong() async throws {
        let stores = AppStores.forTests()
        let s = stores.root
        #expect(await closes(SheetRouter(stores: stores, sheet: .newProject)) == 0, "nothing to close")
        for sheet in everySheet(s) {
            s.show(sheet)
            s.fail(refused)
            s.toast = "已复制"
            s.serviceLostAt = Date(timeIntervalSinceNow: -10)
            #expect(await closes(SheetRouter(stores: stores, sheet: sheet)) == 3, "\(sheet.id)")
            (s.toast, s.serviceLostAt) = (nil, nil)
        }
        s.toast = "已复制"
        #expect(await closes(WindowNotices(store: s)) == 0, "none behind the sheet")
        s.toast = nil
        s.closeSheet()
        s.fail(refused)
        #expect(await closes(WindowNotices(store: s)) == 1)
    }

    /// More than there is room for scrolls within it, so that every × can be reached; otherwise the
    /// cards take no more of the window than they cover.
    @Test func theCardsKeepWithinTheWindow() async {
        let s = AppStores.forTests().root
        for n in 0..<3 { s.fail(APIError(status: 400, message: "没有这个时区：\(n)")) }
        func height(in room: CGFloat) async -> CGFloat {
            var height: CGFloat = 0
            let window = shown(WindowNotices(store: s).onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
                .frame(maxHeight: .infinity, alignment: .top), CGSize(width: 980, height: room))
            for _ in 0..<5 { try? await Task.sleep(for: .milliseconds(5)); window.contentView?.layoutSubtreeIfNeeded() }
            return height
        }
        let roomy = await height(in: 900), low = await height(in: 200)
        #expect(roomy > 200 && roomy < 600, "\(roomy)")
        #expect(low > 100 && low <= 200, "\(low)")
    }

    /// How many × `view` shows in a window.
    private func closes(_ view: some View) async -> Int {
        let probes = DriverProbes()
        let window = shown(view.environment(\.probes, probes), CGSize(width: 980, height: 640))
        for _ in 0..<5 { try? await Task.sleep(for: .milliseconds(5)) }
        let n = probes.buttons[L.text("关闭")]?.count ?? 0
        window.contentView = nil
        return n
    }

    private func shown(_ view: some View, _ size: CGSize) -> NSWindow {
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let host = NSHostingView(rootView: view)
        host.sizingOptions = []
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        return window
    }
}
