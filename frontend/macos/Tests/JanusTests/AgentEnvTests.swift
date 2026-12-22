@testable import JanusBase
@testable import JanusSettings
@testable import JanusWire
import Testing

/// Hiding a path adds it once; showing it again takes it out.
@Test func theHiddenListTakesAPathOnceAndGivesItBack() {
    let list = HostEnv.with([".codex"], ".aws", hide: true)
    #expect(list == [".codex", ".aws"])
    #expect(HostEnv.with(list, ".aws", hide: true) == list)
    #expect(HostEnv.with(list, ".codex", hide: false) == [".aws"])
    #expect(HostEnv.title(.agent) == expectedCopy("Agent 自己的配置", "Agents' own settings"))
    #expect(HostEnv.title(.custom) == expectedCopy("你加的", "Added by you"))
}

/// The list shows what is on this Mac, and what the person added even before it is there.
@Test func theHiddenListShowsWhatIsHereAndWhatThePersonAdded() {
    let hidden: [JSON] = [["path": ".codex", "why": "agent", "here": true], ["path": ".grok", "why": "agent", "here": false],
                          ["path": ".mine", "why": "custom", "here": false]]
    #expect(HostEnv.shown(hidden).map(\.["path"].str) == [".codex", ".mine"])
}

/// The list is under why each path is on it, the person's own last; a reason with nothing on this
/// Mac has no group, so it is not a title over nothing.
@Test func theHiddenListIsGroupedByWhyWithoutEmptyGroups() {
    let hidden: [JSON] = [["path": ".mine", "why": "custom", "here": true], ["path": ".codex", "why": "agent", "here": true],
                          ["path": ".claude", "why": "agent", "here": true], ["path": ".grok", "why": "agent", "here": false]]
    let groups = HostEnv.groups(hidden)
    #expect(groups.map(\.why) == [.agent, .custom])
    #expect(groups.map { $0.paths.map(\.["path"].str) } == [[".codex", ".claude"], [".mine"]])
    #expect(HostEnv.groups([hidden[0], hidden[3]]).map(\.why) == [.custom])
}

/// Each kind keeps its own environment text: Claude Code's custom API lines do not follow the
/// person to Pi's API keys, and come back when they go back to Claude Code.
@Test func eachKindKeepsItsOwnEnvironmentText() {
    var drafts = EnvDrafts()
    let claude = EnvDrafts.place(kind: "claude", envAuth: true), pi = EnvDrafts.place(kind: "pi", envAuth: true)
    #expect(drafts.move("export ANTHROPIC_AUTH_TOKEN=sk-1", from: claude, to: pi) == "")
    #expect(drafts.move("export DEEPSEEK_API_KEY=sk-2", from: pi, to: claude) == "export ANTHROPIC_AUTH_TOKEN=sk-1")
    #expect(drafts.move("export ANTHROPIC_AUTH_TOKEN=sk-1", from: claude, to: pi) == "export DEEPSEEK_API_KEY=sk-2")
    // A kind's auth and its advanced setting are two places too; staying put keeps the text.
    #expect(drafts.move("A=1", from: pi, to: EnvDrafts.place(kind: "pi", envAuth: false)) == "")
    #expect(drafts.move("B=2", from: pi, to: pi) == "B=2")
}
