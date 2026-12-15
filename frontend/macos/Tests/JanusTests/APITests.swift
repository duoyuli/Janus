import Foundation
import Testing
@testable import Janus

/// Every request says the app's language, after whatever the path already asks.
@Test func everyRequestSaysTheAppsLanguage() {
    let api = API(base: URL(string: "http://127.0.0.1:7878")!)
    let lang = L.serverLanguage
    #expect(api.url("/api/setup").absoluteString == "http://127.0.0.1:7878/api/setup?lang=\(lang)")
    #expect(api.url("/api/solos?kind=chat&limit=50").absoluteString == "http://127.0.0.1:7878/api/solos?kind=chat&limit=50&lang=\(lang)")
}

/// `API.url` is the one place a request names its language: no screen writes `lang=` itself, so
/// none can forget it or write it twice.
@Test func noRequestWritesItsLanguageByHand() throws {
    let src = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../Sources/Janus").standardizedFileURL
    let files = FileManager.default.enumerator(at: src, includingPropertiesForKeys: nil)?
        .compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" && $0.lastPathComponent != "API.swift" } ?? []
    var found: [String] = []
    for file in files {
        for (i, line) in try String(contentsOf: file, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
            let code = line.components(separatedBy: "//").first ?? ""
            if code.contains("lang=") { found.append("\(file.lastPathComponent):\(i + 1)") }
        }
    }
    #expect(found.isEmpty, "let API.url add the language: \(found)")
}

/// A refusal reads back as the server's problem: its words, its buttons by where they go, and the
/// one line for where only text goes; a body that is not one stays as its text.
@Test func aRefusalReadsBackAsTheServersProblem() throws {
    let body = #"{"message":"模型接口的地址不对：把 /v1 去掉。","error":{"title":"模型接口的地址不对","fix":"把 /v1 去掉。","owner":"user","detail":"404 {}","actions":[{"label":"去设置 › 管家","to":{"kind":"open","place":"steward"}},{"label":"重试","to":{"kind":"retry"}},{"label":"x","to":{"kind":"warp"}},{"label":"y","to":{"kind":"open","place":"moon"}}]}}"#
    let e = APIError(status: 400, body: Data(body.utf8))
    #expect(e.message == "模型接口的地址不对：把 /v1 去掉。")
    let p = try #require(e.problem)
    #expect(p.title == "模型接口的地址不对" && p.fix == "把 /v1 去掉。" && p.owner == .user && p.hasDetail)
    #expect(p.actions.map(\.target) == [.open(place: .steward, item: nil), .retry], "a target or a place it does not know is left out")
    #expect(Problem.of(e) == p)
    let plain = APIError(status: 502, body: Data("Bad Gateway".utf8))
    #expect(plain.problem == nil && plain.message == "Bad Gateway")
    #expect(Problem.of(APIError(status: 0, message: "refused")).owner == .wait, "the service gone is waited out")
}

/// 「反馈这个问题」 writes what failed, what to do and the details in the issue.
@Test func reportingAProblemWritesWhatFailedAndItsDetails() {
    var p = Problem(title: "找不到 Claude Code 的程序", fix: "点「检查」。", owner: .user, detail: "No such file or directory")
    p.context = "没法开始检查"
    #expect(p.report == "没法开始检查：找不到 Claude Code 的程序\n点「检查」。\n\n\(L.text("详细信息："))\nNo such file or directory")
    #expect(p.line == "找不到 Claude Code 的程序：点「检查」。")
}

/// The logs the server names for a problem come back as it sent them, to be handed back when the
/// problem is reported; a problem without them names none.
@Test func aProblemKeepsWhoseLogsGoWithIt() throws {
    let run = try #require(Problem(try JSON.parse(Data(#"{"title":"子任务失败","logs":{"kind":"run","id":"r1"}}"#.utf8))))
    #expect(run.logs == ["kind": "run", "id": "r1"])
    #expect(Problem(run.json) == run)
    let none = try #require(Problem(try JSON.parse(Data(#"{"title":"目标不能为空"}"#.utf8))))
    #expect(none.logs.isNull)
}
