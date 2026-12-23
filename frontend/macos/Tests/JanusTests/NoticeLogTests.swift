@testable import JanusDriver
@testable import JanusShell
@testable import JanusState
import Testing

/// What a test driving the app reads of a notice does not depend on it still showing.
@MainActor @Test func aNoticeIsReadAfterItWent() async {
    let store = AppStores.forTests().root, log = NoticeLog()
    /// Shown and gone again, before anyone asks.
    func say(_ text: String) async {
        store.toast = text
        for _ in 0..<200 where log.all.last != text { await Task.yield() }
        store.toast = nil
        for _ in 0..<20 { await Task.yield() }
    }
    log.begin(on: store)
    #expect(log.latest == nil)
    await say("收进 2 条新内容")
    log.hear()
    #expect(log.latest == "收进 2 条新内容")
    log.begin(on: store)
    #expect(log.latest == nil, "said in an earlier batch")
    await say("已删除 临时工")
    log.begin(on: store)
    #expect(log.all == ["收进 2 条新内容", "已删除 临时工"], "said between two batches")
    store.toast = "已复制"
    log.begin(on: store)
    #expect(log.latest == "已复制", "still up when the batch began")
}
