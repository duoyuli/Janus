import Foundation
@testable import JanusBase
@testable import JanusSettings
@testable import JanusSolos
@testable import JanusState
@testable import JanusSteward
@testable import JanusWire
import Testing

/// The backend's Rust sources: the service's (`backend/src`) and its packages' (`backend/crates/*/src`).
private let backend = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    .appendingPathComponent("../../../../backend").standardizedFileURL

private func backendSources() -> [URL] {
    let crates = (try? FileManager.default.contentsOfDirectory(at: backend.appendingPathComponent("crates"), includingPropertiesForKeys: nil)) ?? []
    let roots = [backend.appendingPathComponent("src")] + crates.map { $0.appendingPathComponent("src") }
    return roots.flatMap { root in
        FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil)?
            .compactMap { $0 as? URL }.filter { $0.pathExtension == "rs" } ?? []
    }
}

/// The strings of one `wire_enum!` in the backend's source (`Name = "value",` lines inside
/// `enum Name {`), wherever in the service or its packages it lives. The app's mirrors are checked
/// against them, so a value added or renamed on one side fails here instead of reading as unknown.
/// `file` (under `backend/`) picks the enum where several share its name.
private func backendEnum(_ name: String, in file: String? = nil) throws -> Set<String> {
    let files = file.map { [backend.appendingPathComponent($0)] } ?? backendSources()
    let head = try Regex("enum \(name) \\{")
    let value = try Regex(#"^\s*\w+ = "([^"]+)",?\s*$"#)
    for file in files {
        let text = try String(contentsOf: file, encoding: .utf8)
        guard let start = text.firstMatch(of: head) else { continue }
        var out: Set<String> = []
        for line in text[start.range.upperBound...].split(separator: "\n", omittingEmptySubsequences: false) {
            if line.trimmingCharacters(in: .whitespaces).hasPrefix("}") { break }
            if let m = line.firstMatch(of: value), let v = m.output[1].substring { out.insert(String(v)) }
        }
        return out
    }
    Issue.record("no enum \(name) under \(backend.path)")
    return []
}

/// The variants of a Rust enum that serde writes by name (`rename_all = "lowercase"` or
/// `"camelCase"`), from `file` under `backend/`, as serde writes them.
private func backendVariants(_ file: String, _ name: String) throws -> Set<String> {
    let src = backend.appendingPathComponent(file)
    let text = try String(contentsOf: src, encoding: .utf8)
    let start = try #require(text.firstMatch(of: try Regex("pub enum \(name) \\{")))
    let variant = try Regex(#"^    ([A-Z]\w*)"#)
    return Set(text[start.range.upperBound...].split(separator: "\n").prefix { !$0.hasPrefix("}") }
        .compactMap { $0.firstMatch(of: variant)?.output[1].substring }.map { $0.prefix(1).lowercased() + $0.dropFirst() })
}

@Test func runAndAgentStatesMatchTheBackend() throws {
    #expect(Set(RecordKind.allCases.map(\.rawValue)) == (try backendEnum("SoloKind")).union(["goal"]))
    #expect(Set(Owner.allCases.map(\.rawValue)) == (try backendEnum("LogOwner")))
    #expect(Set(RunOrigin.allCases.map(\.rawValue)) == (try backendEnum("RunOrigin")))
    #expect(Set(MemberStatus.allCases.map(\.rawValue)) == (try backendEnum("MemberStatus")))
}

/// The settings' and the steward's states the app compares: a source's kind and a connector's
/// preset, a runtime's job.
@Test func settingsAndStewardStatesMatchTheBackend() throws {
    #expect(Set(SourceKind.allCases.map(\.rawValue)) == (try backendEnum("SourceKind")))
    #expect(Set(ConnectorPreset.allCases.map(\.rawValue)) == (try backendEnum("Preset")))
    #expect(Set(RuntimeJob.State.allCases.map(\.rawValue)) == (try backendEnum("JobState")))
    #expect(Set(RuntimeJob.Action.allCases.map(\.rawValue)) == (try backendEnum("JobAction")))
    // The WeChat view's states are written where the view is built.
    let wechat = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-steward/src/wechat/mod.rs").standardizedFileURL, encoding: .utf8)
    let states = Set(wechat.matches(of: try Regex(#"view\["state"\] = json!\("(\w+)"\)"#)).compactMap { $0.output[1].substring.map(String.init) })
    #expect(Set(WechatState.allCases.map(\.rawValue)) == states)
    #expect(WechatState.of(["state": "lapsed"]).linked && WechatState.of(["state": "新的"]) == .off)
    #expect(Set(WechatStep.allCases.map(\.rawValue)) == (try backendEnum("Step", in: "crates/janus-steward/src/wechat/mod.rs")))
}

/// The kinds the app tells apart by name: an agent's phase, sign-in method and check steps, a
/// field's and a session control's type, a runtime line's state, an inbox entry's kind, a Loop's state and its
/// schedule's shape.
@Test func comparedKindsMatchTheBackend() throws {
    #expect(Set(AgentPhase.allCases.map(\.rawValue)) == (try backendEnum("AgentPhase")))
    #expect(Set(AuthMethod.allCases.map(\.rawValue)) == (try backendEnum("AuthMethod")))
    #expect(Set(FieldType.allCases.map(\.rawValue)) == (try backendEnum("FieldType")))
    // A check step's states are the ones `check_steps` writes.
    let setup = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-setup/src/view/mod.rs").standardizedFileURL, encoding: .utf8)
    let fn = try #require(setup.firstMatch(of: try Regex(#"(?s)let state = match step.*?\};"#)))
    let states = Set(setup[fn.range].matches(of: try Regex(#"=> "(\w+)""#)).compactMap { $0.output[1].substring.map(String.init) })
    #expect(Set(CheckStepState.allCases.map(\.rawValue)) == states)
    // A session control's types are the two `session_options.rs` keeps.
    let options = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-agents/src/session_options.rs").standardizedFileURL, encoding: .utf8)
    let kept = try #require(options.firstMatch(of: try Regex(#"if kind != "(\w+)" && kind != "(\w+)""#)))
    #expect(Set(ControlType.allCases.map(\.rawValue)) == Set([kept.output[1].substring, kept.output[2].substring].compactMap { $0.map(String.init) }))
    #expect(Set(RuntimeText.State.allCases.map(\.rawValue)) == (try backendEnum("CardState")))
    #expect(Set(LoopState.allCases.map(\.rawValue)) == (try backendEnum("LoopState")))
    #expect(Set(LoopAction.allCases.map(\.rawValue)) == (try backendEnum("LoopAction")))
    // An entry's own kinds are written in `InboxKind::as_str`, the rest are what an item waits on.
    // A kind with fields is matched as `InboxKind::Delivered { .. }`.
    let entries = try String(contentsOf: backend.appendingPathComponent("crates/janus-model/src/inbox.rs"), encoding: .utf8)
    let own = Set(entries.matches(of: try Regex(#"InboxKind::\w+(?: \{ \.\. \})? => "(\w+)""#)).compactMap { $0.output[1].substring.map(String.init) })
    #expect(Set(InboxKind.allCases.map(\.rawValue)) == (try backendEnum("PendingKind")).union(own))
    #expect(Set(LoopSchedule.Kind.allCases.map(\.rawValue)) == (try backendVariants("crates/janus-solos/src/loops/words.rs", "Shape")))
}

/// Why a path is hidden from agents: the defaults' reasons, or the person's own.
@Test func hiddenPathReasonsMatchTheBackend() throws {
    let env = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-agents/src/host_env.rs").standardizedFileURL, encoding: .utf8)
    var whys = Set(env.matches(of: try Regex(#"Why::\w+ => "(\w+)""#)).compactMap { $0.output[1].substring.map(String.init) })
    let own = try #require(env.firstMatch(of: try Regex(#"map_or\("(\w+)", \|\(_, w\)\| w\.as_str\(\)\)"#)))
    whys.insert(String(try #require(own.output[1].substring)))
    #expect(Set(HostEnv.Why.allCases.map(\.rawValue)) == whys)
}

/// The places a problem's button opens.
@Test func problemPlacesMatchTheBackend() throws {
    #expect(Set(Problem.Place.allCases.map(\.rawValue)) == (try backendEnum("Place", in: "crates/janus-base/src/problem/mod.rs")))
}

/// Which network a phone pairing link is on.
@Test func phoneNetworksMatchTheBackend() throws {
    #expect(Set(PhoneNetwork.allCases.map(\.rawValue)) == (try backendVariants("crates/janus-devices/src/lib.rs", "Network")))
}

/// Where a follow-up is.
@Test func followUpStatesMatchTheBackend() throws {
    #expect(Set(FollowUpState.allCases.map(\.rawValue)) == (try backendEnum("FollowUpState")))
}

/// What a wiki page is about.
@Test func wikiPageKindsMatchTheBackend() throws {
    #expect(Set(WikiPageKind.allCases.map(\.rawValue)) == (try backendEnum("PageKind", in: "crates/janus-steward/src/wiki/page.rs")))
}

/// What a row of the steward's activity offers: the two actions its view writes.
@Test func activityActionsMatchTheBackend() throws {
    let activity = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-steward/src/view/activity.rs").standardizedFileURL, encoding: .utf8)
    let brief = try #require(activity.firstMatch(of: try Regex(#""action": kept\.then_some\("(\w+)"\)"#)))
    let undo = try #require(activity.firstMatch(of: try Regex(#"None => \(Some\("(\w+)"\), Some\(e\.id"#)))
    #expect(Set(ActivityAction.allCases.map(\.rawValue)) == Set([brief.output[1].substring, undo.output[1].substring].compactMap { $0.map(String.init) }))
}

/// How often the steward tidies a folder, and what each change of its plan does.
@Test func tidyingMatchesTheBackend() throws {
    #expect(Set(TidyEvery.allCases.map(\.rawValue)) == (try backendEnum("TidyEvery")))
    let tidy = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-steward/src/tidy/mod.rs").standardizedFileURL, encoding: .utf8)
    let kinds = Set(tidy.matches(of: try Regex(#"TidyOp::\w+ \{ \.\. \} => "(\w+)""#)).compactMap { $0.output[1].substring.map(String.init) })
    #expect(Set(TidyChangeKind.allCases.map(\.rawValue)) == kinds)
}

/// What a row of the steward's conversation is: a message's kind, or the summary row the view adds.
@Test func stewardMessagesMatchTheBackend() throws {
    #expect(Set(StewardMessageKind.allCases.map(\.rawValue)) == (try backendEnum("MessageKind")).union(["summary"]))
}

/// Who a chat is with and where it works, as its record keeps them.
@Test func chatPlacesMatchTheBackend() throws {
    #expect(Set(ChatPlace.With.allCases.map(\.rawValue)) == (try backendEnum("ChatWith")))
    #expect(Set(ChatPlace.Dir.allCases.map(\.rawValue)) == (try backendEnum("ChatDir")))
    let c = ChatPlace(["snapshot": ["chat": ["with": "agent", "dir": "project"]]])
    #expect(c.with == .agent && c.dir == .project)
}

/// The library's kinds the app tells apart: an item's kind, an MCP server's transport, where an
/// item came from, and how the router's catalog gives skills.
@Test func libraryKindsMatchTheBackend() throws {
    #expect(Set(AppStore.LibraryKind.allCases.map(\.rawValue)) == (try backendVariants("crates/janus-library/src/lib.rs", "ResourceKind")))
    #expect(Set(Library.Transport.allCases.map(\.rawValue)) == (try backendVariants("crates/janus-library/src/mcp/mod.rs", "McpServer")))
    #expect(Set(Library.Origin.allCases.map(\.rawValue)) == (try backendVariants("crates/janus-library/src/lib.rs", "Origin")))
    let library = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-library/src/lib.rs").standardizedFileURL, encoding: .utf8)
    let catalog = try #require(library.firstMatch(of: try Regex(#"let catalog = if \w+\.listed \{ "(\w+)" \} else \{ "(\w+)" \}"#)))
    #expect(Set(Library.Catalog.allCases.map(\.rawValue)) == Set([catalog.output[1].substring, catalog.output[2].substring].compactMap { $0.map(String.init) }))
}

/// The commands Janus answers itself in a session's composer.
@Test func janusCommandsMatchTheBackend() throws {
    #expect(Set(Served.Session.JanusCommand.allCases.map(\.rawValue)) == (try backendEnum("JanusCommand")))
}

/// What a conversation's rows and lines are.
@Test func conversationKindsMatchTheBackend() throws {
    #expect(Set(Served.Session.RowKind.allCases.map(\.rawValue)) == (try backendVariants("crates/janus-view/src/turns.rs", "Row")))
    #expect(Set(ServedLine.Kind.allCases.map(\.rawValue)) == (try backendVariants("crates/janus-view/src/lines.rs", "Line")))
}

/// The symbols an event is drawn with: the names `event_mark` gives.
@Test func eventIconsMatchTheBackend() throws {
    let page = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-view/src/page.rs").standardizedFileURL, encoding: .utf8)
    let fn = try #require(page.firstMatch(of: try Regex(#"(?s)pub fn event_mark\(.*?EventMark \{ icon"#)))
    let icons = Set(page[fn.range].matches(of: try Regex(#"=> "(\w+)""#)).compactMap { $0.output[1].substring.map(String.init) })
    #expect(Set(EventMark.Icon.allCases.map(\.rawValue)) == icons)
}

/// What a trace row shows under its text: the kinds `page.rs` writes.
@Test func traceDetailsMatchTheBackend() throws {
    let page = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-view/src/page.rs").standardizedFileURL, encoding: .utf8)
    let kinds = Set(page.matches(of: try Regex(#"(?:plain\(|Detail \{ kind: )"(\w+)""#)).compactMap { $0.output[1].substring.map(String.init) })
    #expect(Set(TraceRow.DetailKind.allCases.map(\.rawValue)) == kinds)
}

/// Who says a delivery's signal: the sources `review.rs` writes.
@Test func reviewSignalSourcesMatchTheBackend() throws {
    let review = try String(contentsOf: URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-view/src/review.rs").standardizedFileURL, encoding: .utf8)
    let sources = Set(review.matches(of: try Regex(#"source: "(\w+)""#)).compactMap { $0.output[1].substring.map(String.init) })
    #expect(Set(ReviewSignal.Source.allCases.map(\.rawValue)) == sources)
}

/// How the person answers an agent's form.
@Test func inputActionsMatchTheBackend() throws {
    #expect(Set(InputAction.allCases.map(\.rawValue)) == (try backendEnum("InputAction")))
}

/// What an output of a run is.
@Test func outputKindsMatchTheBackend() throws {
    #expect(Set(OutputKind.allCases.map(\.rawValue)) == (try backendEnum("OutputKind")))
}

/// How a message went into a session, which the app also knows as `pending` before the server said.
@Test func deliveriesMatchTheBackend() throws {
    #expect(Set(MessageDelivery.allCases.map(\.rawValue)) == (try backendEnum("Delivery")).union(["pending"]))
}

/// Every action the app sends is one the server takes (`RecordAction::name` and `SessionAction::name`
/// in `janus-session`'s `action/mod.rs`), and a session's actions carry the session the way `SessionTarget` reads it.
@Test func runActionsMatchTheBackend() throws {
    let src = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .appendingPathComponent("../../../../backend/crates/janus-session/src/action/mod.rs").standardizedFileURL
    let text = try String(contentsOf: src, encoding: .utf8)
    let names = Set(text.matches(of: try Regex(#"(?:RecordAction|SessionAction)::\w+(?:\s*\{ \.\. \}|\(_\))? => "(\w+)""#)).compactMap { $0.output[1].substring.map(String.init) })
    let lead = SessionTarget.member("lead")
    // Answers to the person's requests: the bodies the server laid out (`ServedCard.Reply`, `QuickAction`).
    let all: [RunAction] = [.served(["type": "answer"]), .served(["type": "approve"]),
                            .served(["type": "input"]), .message(lead, text: "hi", images: []),
                            .retract(lead, id: "m1"), .goal("只加除法"), .control(lead, id: "mode", value: "plan", via: "mode"), .interrupt(lead), .takeOver(lead), .handBack(lead), .finish(lead),
                            .pause, .resume, .start, .cancel, .accept, .resumeRun, .open, .rename("周报"),
                            // Where the result goes: the body the server writes (`page.git`).
                            .served(["type": "mergeTarget", "branch": "janus/r1"])]
    #expect(Set(all.map(\.name)) == names)
    #expect(RunAction.message(.subtask("T1"), text: "hi", images: []).body == ["type": "message", "subtask": "T1", "member": "", "text": "hi"])
    #expect(RunAction.goal("只加除法").body == ["type": "goal", "text": "只加除法"])
    #expect(RunAction.retract(.subtask("T1"), id: "m1").body == ["type": "retract", "subtask": "T1", "member": "", "id": "m1"])
    #expect(RunAction.handBack(lead).body == ["type": "handBack", "subtask": "", "member": "lead"])
    #expect(RunAction.open.body == ["type": "open"])
    // The title as typed: the server trims it and says why it refuses one.
    #expect(RunAction.rename(" 周报 ").body == ["type": "rename", "title": " 周报 "])
    #expect(!RunAction.rename("周报").reopens)
}

/// A card's answer is filled where the server's reply says and is ready only when every need is
/// filled: the app knows no card's rules (`backend/crates/janus-view/src/cards.rs`, `Reply`; the web client
/// fills it the same way, `frontend/web/src/lib/reply.ts`).
@Test func cardRepliesAreFilledWhereTheServerSays() {
    let question = ServedCard.Reply(["body": ["type": "answer", "key": "q1", "subtask": "T1", "answer": "", "note": ""],
                                     "pick": "answer", "text": "note", "needs": [["at": ["answer"], "title": "回答"]]])
    #expect(question.fill(text: "只写了说明").missing.map(\.title) == ["回答"])
    #expect(question.fill(pick: "测试", text: " 先试试 ").body == ["type": "answer", "key": "q1", "subtask": "T1", "answer": "测试", "note": "先试试"])
    let decision = ServedCard.Reply(["body": question.body, "pick": "answer", "text": "note", "free": "answer",
                                     "needs": [["at": ["answer"], "title": "回答"]]])
    let words = decision.fill(text: " 中文 ")
    #expect(words.missing.isEmpty && words.body["answer"] == "中文" && words.body["note"] == "")
    #expect(decision.fill(pick: "英文", text: "给海外读者").body["note"] == "给海外读者")
    let form = ServedCard.Reply(["body": ["type": "input", "key": "f1", "action": "accept", "content": [:]], "form": "content",
                                 "needs": [["at": ["content", "name"], "title": "名字"]]])
    let empty = form.fill(form: ["name": "", "tags": [], "age": .null, "ok": false])
    #expect(empty.body["content"] == ["ok": false] && empty.missing.map(\.title) == ["名字"])
    #expect(form.fill(form: ["name": "Ada"]).missing.isEmpty)
}
