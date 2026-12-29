@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusSteward
import JanusWire
import Testing

/// A routine's form: what it opens with, what it still asks for and what it sends.
@MainActor struct StewardRoutineTests {
    private let weekly: JSON = ["n": 3, "name": "周报", "trigger": ["kind": "schedule", "cron": "0 17 * * 5"],
                                "shape": ["kind": "weekly", "hour": 17, "minute": 0, "day": 5], "look": "这周的改动", "deliver": "一份周报"]
    private let issues: JSON = ["n": 4, "name": "登录", "trigger": ["kind": "items", "sources": ["s1"], "words": ["登录", "sign in"]],
                                "look": "提到登录的", "deliver": "一份回复"]

    /// Opened and saved untouched, it sends the routine as it is.
    @Test func aFormSendsWhatItOpenedWith() {
        for r in [weekly, issues] {
            let d = RoutineDraft(r, offered: ["s1"])
            #expect(d.missing == nil)
            #expect(d.body["trigger"] == r["trigger"])
            for field in ["name", "look", "deliver"] { #expect(d.body[field] == r[field]) }
        }
    }

    /// Words are parted by a comma of either width or a new line, and blank ones are none.
    @Test func wordsArePartedAsPeopleTypeThem() {
        var d = RoutineDraft(issues, offered: ["s1"])
        d.words = " 登录，sign in, ,\n密码 "
        #expect(d.body["trigger"]["words"].strings == ["登录", "sign in", "密码"])
    }

    /// One by items with neither a source nor a word would be done for everything: it is not saved.
    @Test func oneByItemsNeedsSomethingToGoBy() {
        var d = RoutineDraft(issues, offered: ["s1"])
        (d.sources, d.words) = ([], " ， ")
        #expect(d.missing != nil)
        d.sources = ["s1"]
        #expect(d.missing == nil)
        d.deliver = "  "
        #expect(d.missing != nil)
    }

    /// One whose sources are all gone is not saved for any source instead, whatever else is changed; one
    /// that still has some goes on with those.
    @Test func oneWhoseSourceIsGoneAsksForAnother() {
        var d = RoutineDraft(issues, offered: ["s2"])
        d.name = "登录问题"
        #expect(d.missing == L.text("原来选的信息源不在了，先重新选一个"))
        d.sources = ["s2"]
        #expect(d.missing == nil)
        d.trigger = .schedule
        d.sources = []
        #expect(d.missing == nil)
        var two = issues
        two["trigger"]["sources"] = ["s1", "s2"]
        let left = RoutineDraft(two, offered: ["s2"])
        #expect(left.missing == nil && left.sources == ["s2"])
    }

    /// Where it would say that none picked is any, it says that another must be, until one is.
    @Test func theHintSaysThatTheSourceIsGone() {
        var d = RoutineDraft(issues, offered: ["s2"])
        let gone = L.text("原来选的信息源不在了，先重新选一个")
        #expect(d.sourcesHint == gone)
        d.sources = ["s2"]
        let usual = d.sourcesHint
        #expect(usual != gone && usual == RoutineDraft(issues, offered: ["s1"]).sourcesHint)
        d.sources = []
        #expect(d.sourcesHint == gone)
    }

    /// Its sheet opens on the routine and closes with it.
    @Test func aRoutineOpensInASheet() {
        let stores = AppStores.forTests()
        stores.steward.stewardRoutine = weekly
        #expect(stores.root.sheet?.id == "routine:3" && stores.steward.stewardRoutine == weekly)
        stores.steward.stewardRoutine = nil
        #expect(stores.root.sheet == nil)
    }
}
