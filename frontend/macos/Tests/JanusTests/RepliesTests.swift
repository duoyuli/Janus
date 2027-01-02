import Foundation
@testable import JanusBase
@testable import JanusState
@testable import JanusWire
import Testing

/// What the service really answers (`backend/testdata/replies.json`, which its own tests keep as it
/// is), read as the app reads it. The Windows app's `RepliesTests` read the same file.
struct RepliesTests {
    private static let replies: JSON = {
        let root = ProcessInfo.processInfo.environment["JANUS_E2E_GUEST"] == "1"
            ? URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
            : URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../..").standardizedFileURL
        return (try? JSON.parse(Data(contentsOf: root.appendingPathComponent("backend/testdata/replies.json")))) ?? .null
    }()

    private var replies: JSON { Self.replies }

    @Test func whatIsSetUpAndTheSidebar() {
        let projects = replies["setup"]["projects"].array.map(Project.init)
        #expect(Set(projects.map(\.whoName)) == ["Fake"])
        #expect(projects.first { $0.id == "notes" }?.agent == "fake")
        #expect(One(replies["setup"]["defaultWho"]) == .agent("fake"))

        let sidebar = SidebarView(replies["sidebar"])
        #expect(sidebar.projects.map(\.name) == ["笔记", "ws"])
        let chat = sidebar.projects.first?.records.first
        #expect(chat?.id == "chat" && chat?.owner == .solo && chat?.waiting == 1 && chat?.time == "等你审批")
        #expect(chat?.label.0 == "会话中" && chat?.label.1 == .blue)
        #expect(sidebar.projects.last?.records.first?.people.map(\.name) == ["lead", "m1"])
        #expect(sidebar.byState.map(\.name).contains("等你"))

        let list = sidebar.getStarted
        #expect(list?.title == "开始使用 Janus" && list?.count == "3 / 4")
        #expect(list?.steps.map(\.done) == [true, true, true, false])
        #expect(list?.steps.last?.next == true && list?.steps.last?.go == .record("goal", .run))
        #expect(list?.steps.first?.go == nil && list?.steps.first?.note == "", "a step done goes nowhere")
    }

    @Test func whatStartingWouldDo() {
        let one = StartDraft(replies["draftForOne"])
        #expect(one.place?.folder == "/work/chats/notes" && one.place?.branch == nil && one.warnings.count == 1)
        #expect(one.controls.map(\.label) == ["模式：ask"])
        let team = StartDraft(replies["draftForTeam"])
        #expect(one.place?.copy == false && team.place?.copy == true)
        #expect(one.takesOthers && team.takesOthers && !StartDraft(replies["draftForProjectHub"]).takesOthers)
        #expect(team.team && team.place?.branch != nil && team.controls.isEmpty && team.problems.isEmpty)
    }

    @Test func aChatWithItsReplyAndOneThatWaits() {
        let chat = Served.Record(replies["chat"])
        #expect(chat.run.kind == .chat && chat.run.status == .running && chat.run.workdir == "/work/chats/notes")
        let session = chat.session(.member("lead"))
        let rows = Served.Session.rows(session.rows, events: { chat.event($0) }, open: [:])
        #expect(rows.count == 6, "the turn starts folded, its one call with it")
        #expect(rows.contains { if case .text(_, let said, true, _, _) = $0 { said.map(\.data["text"].str) == ["回复：记一笔 [notice] [write todo.md]"] } else { false } })
        #expect(session.mode.enabled && session.mode.buttons.map(\.label) == ["发送"])

        let waiting = Served.Record(replies["chatWaiting"]).session(.member("lead"))
        #expect(waiting.requests.count == 1 && waiting.busy && waiting.mode.buttons.map(\.label) == ["停止这一轮", "排队"], "its agent does not take a message into the turn")
        #expect(LivePreview(replies["live"]["previews"]["member:lead"]).text.hasPrefix("第 1 行"))
    }

    @Test func aChatInACopy() {
        let copy = Served.Record(replies["chatInCopy"]).page.copy
        #expect(copy?.note == "在副本里改" && copy?.left?.text == "2 个文件还在副本里，没进 main" && copy?.left?.diff.ofRun == true)
        #expect(Served.Record(replies["chat"]).page.copy == nil, "one in the folder itself says nothing of a copy")

        let row = RecordRow(replies["rowInCopy"])
        #expect(row.inCopy?.files == 2 && row.inCopy?.hint.hasSuffix("\n2 个文件还在副本里，没进 main") == true)
        #expect(SidebarView(replies["sidebar"]).projects.flatMap(\.records).allSatisfy { $0.inCopy == nil })
    }

    @Test func whatAChatHandedOut() {
        let desk = Served.Record(replies["chatDispatching"])
        // One waits on the person, one is done.
        let asks = desk.page.dispatched?.items.first, item = desk.page.dispatched?.items.last
        #expect(asks?.waiting == true && asks?.state.0 == "等你审批" && asks?.canStop == true && desk.page.dispatched?.waitingLine == "1 件等你")
        let card = desk.cards.first
        #expect(card?.of?.ref == asks?.ref && card?.of?.by?.name == "Fake" && card?.key.hasPrefix("\(asks?.id ?? "-")/") == true && card?.diffs.first?.path.hasSuffix("team.md") == true)
        #expect(desk.session(.member("lead")).requests.map(\.key) == desk.cards.map(\.key), "it is asked over this conversation's composer")
        #expect(InboxEntry(replies["inbox"]["pending"].array[0]).at == .solo(replies["rowDispatching"]["id"].str), "and the inbox leads here")
        #expect(desk.page.dispatched?.items.count == 2 && item?.ref.title == "改 CSV 导出" && item?.ref.owner == .solo && item?.who == "Fake" && item?.canStop == false)
        #expect(desk.page.dispatched?.line == "" && desk.page.note == "只看不改，要改的派出去" && item?.state.0 == "还没合并")
        #expect(desk.lines.values.contains { if case .dispatched(let id) = $0 { id == item?.id } else { false } })
        #expect(desk.lines.values.contains { if case .handedBack(let b) = $0 { b.id == item?.id && b.who == "Fake" && b.line == "Fake 交回「改 CSV 导出」：改好了。" && b.text.hasSuffix("测试都过了。") } else { false } })
        // What it did to that work, what it brought to a branch, and the request it left to the person.
        #expect(desk.lines.values.contains { if case .act(let a) = $0 { a.said == "表头也要" && a.spans.contains { $0.open == .record(id: item?.id ?? "", owner: .solo) } } else { false } })
        #expect(desk.lines.values.contains { if case .merged(let b) = $0 { b.title == "项目主控合并到了 main" && b.files == "改了 2 个文件" && b.undo.hasPrefix("git revert ") } else { false } })
        #expect(desk.lines.values.contains { if case .handedBack(let b) = $0, let asked = b.asked { asked.you && asked.code == "#1" && card.map(asked.asks) == true } else { false } }, "answered with its card")

        let work = Served.Record(replies["chatDispatched"])
        #expect(work.page.from?.id == replies["rowDispatching"]["id"].string && work.page.from?.title == "对账的两个问题" && work.page.dispatched == nil)
        #expect(work.page.from?.owner == .solo && work.page.goalBy == nil, "a chat's messages say who handed it out")
        #expect(work.lines.values.contains { if case .bubbles(let said) = $0 { said.first?.by?.line == "项目主控派给 Fake" && said.first?.by?.back == true && said.first?.by?.people.map(\.name) == ["项目主控"] } else { false } })
        #expect(desk.lines.values.contains { if case .bubbles(let said) = $0 { said.count == 1 && said[0].by == nil } else { false } }, "what the person said is theirs")
        let row = RecordRow(replies["rowDispatching"])
        #expect(row.under?.records.map(\.id) == desk.page.dispatched?.items.map(\.id) && row.under?.label == "等你审批" && row.under?.records.first?.origin == .chat)
    }

    @Test func aTeamsWork() {
        let task = Served.Record(replies["task"])
        #expect(task.run.kind == .goal && task.run.status == .delivered && task.run.goal == "测试")
        #expect(task.subtasks["T1"]?.status == .succeeded && task.latestDelivery?.n == 1 && task.review != nil)
        #expect(task.members.map(\.id).contains("m1"))
    }

    /// A newer service says more than this app knows: more fields, kinds of rows, lines and buttons
    /// it has no name for. Nothing of what it does know reads otherwise.
    @Test func whatALaterServiceAddsChangesNothing() {
        let later = Self.later(replies)
        #expect(later != replies && Self.told(later) == Self.told(replies))
    }

    private static func later(_ j: JSON) -> JSON {
        switch j {
        case .array(let items):
            let more: JSON? = items.first?["gap"].exists == true ? ["kind": "fromLater", "id": 9999] : items.first?["act"].exists == true ? ["act": "fromLater", "label": "?"] : nil
            return .array(items.map(later) + (more.map { [$0] } ?? []))
        case .object(let fields) where !fields.isEmpty:
            return .object(fields.mapValues(later).merging(["fromLater": ["x": 1]]) { mine, _ in mine })
        default: return j
        }
    }

    /// What the pages show of `replies`.
    private static func told(_ replies: JSON) -> [String] {
        var told = replies["setup"]["projects"].array.map(Project.init).map { "\($0.id) \($0.name) \($0.path) \($0.whoName) \($0.problems.count)" }
        let sidebar = SidebarView(replies["sidebar"])
        for group in sidebar.projects + sidebar.byState {
            told += group.records.map { "\(group.name) \(group.waiting) \(group.working) \(group.more): \($0.id) \($0.title) \($0.label) \($0.waiting) \($0.time) \($0.people.count)" }
        }
        for draft in [StartDraft(replies["draftForOne"]), StartDraft(replies["draftForTeam"])] {
            told.append("\(String(describing: draft.place)) \(draft.controls.count) \(draft.warnings) \(draft.problems.count)")
        }
        for record in ["chat", "chatWaiting", "chatDispatching", "chatDispatched", "task"].map({ Served.Record(replies[$0]) }) {
            told.append("\(record.title) \(record.capsule) \(record.run.status) \(record.order) \(record.deliveries.count) \(record.members.map(\.id))")
            let session = record.session(.member("lead"))
            told.append("\(session.mode.state) \(session.mode.placeholder) \(session.mode.buttons.map(\.label)) \(session.requests.count) \(session.controlsState)")
            told += Served.Session.rows(session.rows, events: { record.event($0) }, open: [:]).map { "\($0.id) \($0.gap)" }
        }
        return told
    }
}
