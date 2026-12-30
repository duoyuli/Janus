@testable import JanusBase
@testable import JanusPeople
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// Who may join a team: the list by group, and a whole group picked at once.
@MainActor
struct TeamChoicesTests {
    private let stores = AppStores.forTests()
    private var store: AppStore { stores.root }
    private func one(_ id: String) -> One { .employee(id) }

    /// 「产品研发」 has pm, dev and off (who can't work now), 「运营」 has ops, new is in no group, and pal
    /// is in the group that always stays, whatever it is called.
    private func people() {
        store.agents = [["id": "a", "name": "Claude Code"]]
        store.employees = [("pal", "老友"), ("pm", "一鸣"), ("dev", "伯君"), ("off", "军"), ("ops", "小马"), ("new", "新人")].map { id, name in
            Employee(["id": JSON(id), "name": JSON(name), "agent": "a", "unavailable": id == "off" ? "还没有绑定 Agent" : .null])
        }
        store.servedEmployeeGroups = [["group": "x", "title": "x", "fixed": true, "employees": ["pal"]],
                                      ["group": "产品研发", "title": "产品研发", "fixed": false, "employees": ["pm", "dev", "off"]],
                                      ["group": "运营", "title": "运营", "fixed": false, "employees": ["ops"]],
                                      ["group": "", "title": "未分组", "fixed": false, "employees": ["new"]]]
        store.leads = [one("pm"), .agent("a"), one("pal"), one("ops")]
    }

    @Test func theListIsByGroupWithoutTheFixedOne() {
        people()
        let all = store.teamChoices()
        #expect(all.agents == [.agent("a")])
        #expect(all.groups.map(\.title) == ["产品研发", "运营", "未分组"], "the server's order and names")
        #expect(all.groups.map(\.whole) == [true, true, false], "those in no group are not picked together")
        #expect(store.teamChoices("老友").isEmpty, "nor found by searching")
        #expect(store.everyEmployee.contains(one("pal")), "still there to pick as the one person")
        store.servedEmployeeGroups = [["group": "x", "title": "x", "fixed": true, "employees": ["pal"]]]
        #expect(store.teamChoices().groups.isEmpty)
    }

    @Test func aGroupIsFoundByItsNameAndPickedOnlyWhole() {
        people()
        let named = store.teamChoices(" 研发 ")
        #expect(named.groups.map(\.people) == [[one("pm"), one("dev"), one("off")]] && named.groups[0].whole && named.agents.isEmpty)
        let some = store.teamChoices("伯君")
        #expect(some.groups.map(\.people) == [[one("dev")]] && !some.groups[0].whole)
        #expect(store.teamChoices("没有的").isEmpty)
    }

    @Test func aWholeGroupJoinsAndLeaves() {
        people()
        let group = [one("pm"), one("dev"), one("off")]
        let before = Crew(lead: .agent("a"), seats: [Seat(who: .agent("a"), job: "写"), Seat(who: one("dev"), clones: 3)])
        #expect(!store.all(group, in: before))
        let with = store.toggled(all: group, in: before)
        #expect(with.seats == before.seats + [Seat(who: one("pm"))], "who can't work now is passed over, the rest stay as they are")
        #expect(with.lead == .agent("a") && store.all(group, in: with), "nor do they count for the whole group being in")
        #expect(store.toggled(all: group, in: with).seats == [before.seats[0]])
        #expect(!store.all([one("off")], in: with) && store.toggled(all: [one("off")], in: with) == with, "nobody there can join")
    }

    @Test func someoneAlwaysStays() {
        people()
        let group = [one("pm"), one("dev"), one("off")]
        let onlyThem = Crew(lead: one("pm"), seats: [Seat(who: one("dev")), Seat(who: one("pm"))])
        #expect(store.toggled(all: group, in: onlyThem).seats.map(\.who) == [one("pm")])
        let more = Crew(lead: one("pm"), seats: onlyThem.seats + [Seat(who: .agent("a"))])
        let left = store.toggled(all: group, in: more)
        #expect(left.seats.map(\.who) == [.agent("a")] && left.lead == .agent("a"), "the lead goes where another may take over")
        let kept = store.toggled(all: group, in: more, leadStays: true)
        #expect(kept.seats.map(\.who) == [one("pm"), .agent("a")] && kept.lead == one("pm"))
    }

    /// One of the fixed group already in a team stays there until taken out, and leads their own chat's.
    @Test func whoeverIsInFromTheFixedGroupStays() {
        people()
        let chat = Crew(lead: one("pal"), seats: [Seat(who: one("pal"))])
        let with = store.toggled(all: [one("ops")], in: chat)
        #expect(with.lead == one("pal") && with.seats.map(\.who) == [one("pal"), one("ops")])
        #expect(store.toggled(all: [one("ops")], in: with) == chat)
        #expect(store.toggled(one("pal"), in: with).seats.map(\.who) == [one("ops")])
    }
}
