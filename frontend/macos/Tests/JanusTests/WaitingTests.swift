import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusSession
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

private let waitingSession = Served.Session([
    "pending": [["id": "m1", "text": "先别动 README", "delivery": "queued", "label": "排队 · 这一轮结束后发送", "tone": "gray", "images": ["/h/a.png"],
                 "acts": [["act": "sendNow", "label": "立即发送", "help": "插进这一轮"], ["act": "edit", "label": "编辑", "help": "放回输入框里改"],
                          ["act": "later", "label": "以后", "help": ""]]],
                ["id": "m2", "text": "正在送", "delivery": "interrupt", "label": "正在打断这一轮", "tone": "blue"]],
    "saidAt": ["7": "今天 18:03", "-12": "昨天 09:20"],
], evs: [])

/// What can be done to a message that waits comes from the server; a button this app does not know is left out.
@Test func aWaitingMessageHasTheServersButtons() {
    let (first, second) = (waitingSession.pending[0], waitingSession.pending[1])
    #expect(first.acts.map(\.act) == [.sendNow, .edit] && first.acts.map(\.label) == ["立即发送", "编辑"] && first.images == ["/h/a.png"])
    #expect(second.acts.isEmpty && second.images.isEmpty, "on its way in already")
    #expect(waitingSession.saidAt == [7: "今天 18:03", -12: "昨天 09:20"])
}

@MainActor
struct WaitingTests {
    /// The words come back before what was typed meanwhile; anything of it that would be lost keeps it in the queue.
    @Test func aMessageTakenBackGoesBeforeWhatWasTyped() async {
        let run = RecordModel(id: "put-back", owner: .solo, store: testStore)
        let lead = SessionTarget.member("lead")
        run.putBack("第一条", images: [], in: lead)
        #expect(run.sessionDrafts[lead] == "第一条")
        run.sessionDrafts[lead] = "写了一点"
        run.putBack("第二条", images: [], in: lead)
        #expect(run.sessionDrafts[lead] == "第二条\n写了一点" && run.sessionImages[lead]?.isEmpty == true)
    }

    /// A message is taken back with all its images or not at all.
    @Test func aMessageWhoseImagesWouldBeLostStays() async {
        let store = AppStores.forTests().root
        let run = RecordModel(id: "put-back", owner: .solo, store: store), lead = SessionTarget.member("lead")
        #expect(await run.pictures([], for: lead)?.isEmpty == true)
        #expect(await run.pictures(["/h/gone.png"], for: lead) == nil)
        #expect(store.toast == L.text("这条消息的图片读不出来，它还在原处"))
        run.sessionImages[lead] = Array(repeating: PastedImage(data: Data(), mimeType: "image/png", name: "a.png"), count: Attach.maxImages)
        #expect(await run.pictures(["/h/a.png"], for: lead) == nil)
        #expect(store.toast == L.text("输入框里最多放 \(Attach.maxImages) 张图片，先去掉几张"))
        #expect(await run.pictures([], for: lead)?.isEmpty == true, "one without images takes no room")
    }

    /// The line under a reply takes the same room whether it shows or not, some of it from the space before what follows;
    /// a reply still being written has none.
    @Test func theLineUnderAReplyKeepsItsRoom() {
        let run = RecordModel(id: "foot", owner: .solo, store: testStore)
        func height(_ said: String?) -> CGFloat {
            let host = NSHostingView(rootView: Text(verbatim: "改好了").modifier(ReplyFoot(run: run, said: said, events: [])).frame(width: 300))
            return host.fittingSize.height
        }
        #expect(height("今天 18:03") - height(nil) == ReplyFoot.height - ReplyFoot.within)
        #expect(ReplyFoot.within <= SessionRhythm.block, "what follows starts below it")
    }
}
