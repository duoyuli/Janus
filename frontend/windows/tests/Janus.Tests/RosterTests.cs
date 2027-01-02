using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>Who can be picked, and a team as it is put together.</summary>
public sealed class RosterTests
{
    private static readonly One Claude = new(One.Kind.Agent, "claude"), Pi = new(One.Kind.Agent, "pi"), Lin = new(One.Kind.Employee, "lin"), Han = new(One.Kind.Employee, "han");

    private const string Setup = """
        {"agents":[{"id":"claude","name":"Claude Code","kind":"claude"},{"id":"pi","name":"Pi","kind":"pi","unavailable":"还没检查过","duty":"Agent 本身，不能当负责人","leadNote":"「Pi」是 Pi，不能担任负责人，可以换成 Claude Code"}],
         "employees":[{"id":"lin","name":"林舟","otherName":"Zhou","duty":"写代码","lead":true,"hue":"green"},{"id":"han","name":"韩松","duty":"审代码","unavailable":"没有绑定 Agent"},
                      {"id":"old","name":"旧人","duty":"写代码","archived":true},{"id":"recruiter","name":"招聘顾问","duty":"设计数字员工"}],
         "leads":[{"employee":"lin"},{"agent":"claude"}],"limits":{"clones":3},"projects":[],
         "presets":[{"id":"duo","name":"两人组","line":"2 人","lead":{"employee":"lin"},"seats":[{"employee":"lin"},{"agent":"claude","clones":2,"job":"查资料"}]}]}
        """;

    private static void With(Func<AppStore, FakeService, Task> test, string setup = Setup) => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/setup", setup);
        var store = service.Store();
        await store.LoadSetup();
        await test(store, service);
    });

    private static void With(Action<AppStore> test) => With((store, _) => { test(store); return Task.CompletedTask; });

    [Fact]
    public void A_team_reads_and_writes_as_the_server_has_it()
    {
        var json = Json.Parse("""{"team":{"lead":{"employee":"lin"},"seats":[{"employee":"lin"},{"agent":"claude","clones":2,"job":"查资料"}],"preset":"duo"}}""");
        var who = Assert.IsType<Who.Team>(Who.Of(json));
        Assert.Equal((Lin, 3, "duo"), (who.Crew.Lead, who.Crew.Sessions, who.Crew.Preset));
        Assert.Equal(json, who.Json);
        Assert.Equal(who, Who.Of(json));
    }

    [Fact]
    public void They_are_named_and_who_is_gone_says_so() => With(store =>
    {
        Assert.Equal(("Claude Code", "claude"), (store.Person(Claude).Name, store.Person(Claude).AgentKind));
        Assert.Equal(("已删除的 Agent", "已删除"), (store.Person(new(One.Kind.Agent, "x")).Name, store.Unavailable(new(One.Kind.Agent, "x"))));
        Assert.Equal(("已删除的数字员工", "已删除"), (store.Person(new(One.Kind.Employee, "x")).Name, store.Unavailable(new(One.Kind.Employee, "x"))));
        Assert.Equal(("Agent 本身，不带额外指令", "Agent 本身，不能当负责人", "写代码"), (store.Duty(Claude), store.Duty(Pi), store.Duty(Lin)));
        Assert.Equal(("两人组", "已删除的预设"), (store.Name(new Who.Preset("duo")), store.Name(new Who.Preset("x"))));
        Assert.Equal(["林舟", "Claude Code"], store.People(new Who.Preset("duo")).Select(p => p.Name));
        Assert.Equal(("两人组（改过）", "临时队伍"), (store.Name(new Who.Team(Crew.Empty with { Preset = "duo" })), store.Name(new Who.Team(Crew.Empty))));
    });

    private static List<PeopleSearch.Row> People(PeopleSearch.Found found) => [.. found.Parts.SelectMany(p => p.People)];

    [Fact]
    public void People_are_searched_by_name_in_either_language_and_by_duty() => With(store =>
    {
        var search = new PeopleSearch(store, one => one == Han);
        var all = search.Now;
        Assert.Equal(["Claude Code", "Pi"], all.Agents.Select(r => r.Person.Name));
        Assert.Equal(["林舟", "韩松", "招聘顾问"], People(all).Select(r => r.Person.Name));
        // One that cannot work says why and cannot be picked; one already picked can still be let go.
        Assert.Equal(("还没检查过", false), (all.Agents[1].Detail, all.Agents[1].Enabled));
        Assert.Equal(("没有绑定 Agent", true, true), (People(all)[1].Detail, People(all)[1].On, People(all)[1].Enabled));
        Assert.False(search.Searchable);
        search.Query = " zhou ";
        Assert.Equal(["林舟"], People(search.Now).Select(r => r.Person.Name));
        search.Query = "审";
        Assert.Equal(["韩松"], People(search.Now).Select(r => r.Person.Name));
        search.Query = "没有";
        Assert.Equal("没有这样的人。", search.Now.Nobody);
        Assert.Equal(["林舟"], People(new PeopleSearch(store, _ => false, leads: true).Now).Select(r => r.Person.Name));
    });

    [Fact]
    public void A_long_list_shows_the_first_until_the_rest_is_asked_for() => With((store, _) =>
    {
        var search = new PeopleSearch(store, _ => false);
        Assert.True(search.Searchable);
        Assert.Equal((6, 3, "常用的数字员工"), (People(search.Now).Count, search.Now.Rest, search.Now.Parts.Single().Title));
        search.Query = "同事";
        Assert.Equal((9, 0, "数字员工"), (People(search.Now).Count, search.Now.Rest, search.Now.Parts.Single().Title));
        search.Query = "";
        search.All = true;
        Assert.Equal((9, 0), (People(search.Now).Count, search.Now.Rest));
        return Task.CompletedTask;
    }, $$"""{"employees":[{{string.Join(',', Enumerable.Range(1, 9).Select(n => $$"""{"id":"e{{n}}","name":"同事 {{n}}"}"""))}}]}""");

    /// <summary>「对话」 is the fixed group; 研发 has 林舟, 韩松, who cannot work now, 苏禾 and one archived; 陈默 is in no group.</summary>
    private const string Grouped = """
        {"agents":[{"id":"claude","name":"Claude Code","kind":"claude"}],
         "employees":[{"id":"friend","name":"老友","duty":"聊天"},{"id":"lin","name":"林舟","duty":"写代码"},{"id":"han","name":"韩松","duty":"审代码","unavailable":"没有绑定 Agent"},{"id":"su","name":"苏禾","duty":"写界面"},
                      {"id":"old","name":"旧人","archived":true},{"id":"chen","name":"陈默","duty":"写文档"},{"id":"qin","name":"秦越","duty":"写文案"}],
         "employeeGroups":[{"group":"对话","title":"Chats","fixed":true,"employees":["friend"]},{"group":"","title":"未分组","employees":["chen"]},{"group":"研发","title":"研发","employees":["lin","han","su","old"]},
                           {"group":"空的","title":"空的","employees":[]},{"group":"市场","title":"市场","employees":["qin"]}],
         "leads":[{"employee":"lin"},{"agent":"claude"},{"employee":"qin"}],"limits":{"clones":3}}
        """;

    private static readonly One Friend = new(One.Kind.Employee, "friend"), Su = new(One.Kind.Employee, "su"), Qin = new(One.Kind.Employee, "qin");

    private static IEnumerable<One> In(CrewDraft draft) => draft.Crew.Seats.Select(s => s.Who);

    [Fact]
    public void Who_may_join_a_team_is_listed_by_group_without_the_fixed_one() => With((store, _) =>
    {
        var search = new CrewSearch(store, new(store, new(Friend, [new(Friend)])));
        Assert.Equal(["Claude Code"], search.Now.Agents.Select(r => r.Person.Name));
        Assert.Equal([("研发", "研发", 3), ("市场", "市场", 1), ("未分组", null, 1)], search.Now.Parts.Select(p => (p.Title, p.Group, p.People.Count)));
        Assert.Equal(0, search.Now.Rest);
        foreach (var words in "老友 Chats 对话 聊天".Split(' '))
        {
            search.Query = words;
            Assert.Equal((0, "没有这样的人。"), (search.Now.Everyone.Count(), search.Now.Nobody));
        }
        // Picking one person still offers everyone.
        Assert.Contains("老友", People(new PeopleSearch(store, _ => false).Now).Select(r => r.Person.Name));
        // A group's name finds all of it; some of a group are not taken as the group.
        search.Query = " 研发 ";
        Assert.Equal(("研发", 3), (search.Now.Parts.Single().Group, People(search.Now).Count));
        search.Query = "林舟";
        Assert.Equal((null, 1), (search.Now.Parts.Single().Group, People(search.Now).Count));
        return Task.CompletedTask;
    }, Grouped);

    [Fact]
    public void A_group_joins_as_one_and_leaves_as_one() => With((store, _) =>
    {
        var draft = new CrewDraft(store, new(Claude, [new(Claude), new(Su, 2, "写首页")]));
        var search = new CrewSearch(store, draft);
        bool Whole() => search.Now.Parts.Single(p => p.Group == "研发").Whole;
        Assert.False(Whole());
        search.Turn("研发");
        // Who cannot work is passed over, and those there stay as they were.
        Assert.Equal((true, Claude), (Whole(), draft.Crew.Lead));
        Assert.Equal([new(Claude), new(Su, 2, "写首页"), new Seat(Lin)], draft.Crew.Seats);
        search.Turn("市场");
        // One who cannot work, there from before, goes with the group.
        draft.Toggle(Han);
        Assert.True(Whole());
        search.Turn("研发");
        Assert.Equal([Claude, Qin], In(draft));
        Assert.False(Whole());
        search.Turn("没有的组");
        search.Turn("对话");
        Assert.Equal([Claude, Qin], In(draft));
        return Task.CompletedTask;
    }, Grouped);

    [Fact]
    public void Somebody_stays_when_a_group_leaves() => With((store, _) =>
    {
        Crew all = new(Lin, [new(Su), new(Lin)]);
        CrewDraft Left(bool emptiable = false)
        {
            var draft = new CrewDraft(store, all, emptiable);
            new CrewSearch(store, draft).Turn("研发");
            return draft;
        }
        Assert.Equal([Lin], In(Left()));
        Assert.Empty(In(Left(emptiable: true)));
        var underWay = new CrewDraft(store, new(Lin, [new(Lin), new(Su), new(Qin)]), leadStays: true);
        new CrewSearch(store, underWay).Turn("研发");
        Assert.Equal([Lin, Qin], In(underWay));
        Assert.Equal(Lin, underWay.Crew.Lead);
        // One of the fixed group who is there already shows in the team, and can go.
        var old = new CrewDraft(store, new(Lin, [new(Lin), new(Friend)]));
        Assert.Equal(["林舟", "老友"], old.Rows.Select(r => r.Person.Name));
        Assert.True(old.Rows.Last().Removable);
        old.Toggle(Friend);
        Assert.Equal([Lin], In(old));
        return Task.CompletedTask;
    }, Grouped);

    [Fact]
    public void With_nobody_at_all_it_says_where_to_begin() => With((store, _) =>
    {
        Assert.Equal("还没有能选的人，先在设置里接入一个 Agent。", new PeopleSearch(store, _ => false).Now.Nobody);
        return Task.CompletedTask;
    }, "{}");

    [Fact]
    public void A_lead_who_can_lead_no_more_stays_until_the_person_picks_another() => With(store =>
    {
        // As a preset has it that was saved when Pi still could.
        Crew kept = new(Pi, [new(Pi), new(Claude, 2), new(Han)], "duo");
        var draft = new CrewDraft(store, store.Settled(kept));
        Assert.Equal(kept, draft.Crew);
        const string Why = "「Pi」是 Pi，不能担任负责人，可以换成 Claude Code";
        Assert.Equal(Why, draft.LeadNote);
        draft.Toggle(Claude);
        Assert.Equal((Pi, Why), (draft.Crew.Lead, draft.LeadNote));
        draft.Toggle(Lin);
        Assert.Equal(Pi, draft.Crew.Lead);
        draft.Lead(Lin);
        Assert.Equal((Lin, null), (draft.Crew.Lead, draft.LeadNote));
        // Alone, one leads nobody: whoever joins can.
        var alone = new CrewDraft(store, store.Settled(new(Pi, [new(Pi)])));
        Assert.Equal((null, null), (alone.Crew.Lead, alone.LeadNote));
        alone.Toggle(Claude);
        Assert.Equal(Claude, alone.Crew.Lead);
        // Under way, the lead is not changed here: the server says what goes.
        Assert.Null(new CrewDraft(store, kept, leadStays: true).LeadNote);
    });

    [Fact]
    public void A_team_keeps_its_lead_and_finds_another_when_they_go() => With(store =>
    {
        var draft = new CrewDraft(store, Crew.Empty);
        draft.Toggle(Han);
        Assert.Null(draft.Crew.Lead);
        draft.Toggle(Pi);
        Assert.Equal("队伍里要有一位能当负责人的", draft.LeadNote);
        draft.Toggle(Claude);
        Assert.Equal(Claude, draft.Crew.Lead);
        draft.Toggle(Lin);
        Assert.Equal(Claude, draft.Crew.Lead);
        draft.Clones(Lin, 3);
        draft.Lead(Lin);
        // Whoever leads works alone, and one who cannot lead is not made to.
        Assert.Equal((Lin, 1), (draft.Crew.Lead, draft.Crew.Seats.Single(s => s.Who == Lin).Clones));
        draft.Lead(Han);
        Assert.Equal(Lin, draft.Crew.Lead);
        draft.Toggle(Lin);
        Assert.Equal(Claude, draft.Crew.Lead);
    });

    [Fact]
    public void Its_rows_say_what_can_be_changed() => With(store =>
    {
        var draft = new CrewDraft(store, store.Preset("duo")!.Crew);
        Assert.Equal(["林舟", "Claude Code"], draft.Rows.Select(r => r.Person.Name));
        var (lead, agent) = (draft.Rows.First(), draft.Rows.Last());
        Assert.Equal((true, null, false), (lead.Leads, lead.Clones, lead.MayLead));
        Assert.Equal((2, 3, true, true), (agent.Clones, agent.MostClones, agent.Asks, agent.MayLead));
        // What is typed is kept, and makes no row anew.
        var before = draft.Rows.ToList();
        draft.Job(Claude, "写测试");
        Assert.Equal(before, draft.Rows);
        Assert.Equal("写测试", draft.Crew.Json["seats"][1]["job"].Str);
        draft.Clones(Claude, 9);
        Assert.Equal(3, draft.Rows.Last().Clones);
        draft.Toggle(Claude);
        // The last one stays, alone: nobody to lead.
        draft.Toggle(Lin);
        var alone = Assert.Single(draft.Rows);
        Assert.Equal((false, false, null), (alone.Leads, alone.Removable, alone.Clones));
        Assert.Equal(new Who.Single(Lin), store.WhoOf(draft.Crew));
    });

    [Fact]
    public void A_team_under_way_keeps_who_leads_it() => With(store =>
    {
        var draft = new CrewDraft(store, store.Preset("duo")!.Crew, leadStays: true);
        draft.Lead(Claude);
        draft.Toggle(Lin);
        Assert.Equal((Lin, 2), (draft.Crew.Lead, draft.Crew.Seats.Count));
        Assert.All(draft.Rows, r => Assert.False(r.MayLead));
        Assert.Equal([false, true], draft.Rows.Select(r => r.Removable));
    });

    [Fact]
    public void A_preset_not_saved_yet_can_be_emptied() => With(store =>
    {
        var draft = new CrewDraft(store, Crew.Empty, emptiable: true);
        draft.Toggle(Lin);
        draft.Toggle(Lin);
        Assert.Empty(draft.Crew.Seats);
    });

    [Fact]
    public void A_preset_unchanged_is_the_preset_itself() => With(store =>
    {
        var crew = store.Preset("duo")!.Crew with { Preset = "duo" };
        Assert.Equal(new Who.Preset("duo"), store.WhoOf(crew with { Seats = [.. crew.Seats.Reverse()] }));
        Assert.IsType<Who.Team>(store.WhoOf(store.Toggled(Han, crew)));
    });

    private sealed class Starts : IStartsWork
    {
        public List<string> Did { get; } = [];
        public Task Chat(One one) { Did.Add("chat " + one.Id); return Task.CompletedTask; }
        public Task Recruit(One one) { Did.Add("recruit " + one.Id); return Task.CompletedTask; }
        public bool Recruits(string chat) => false;
        public void Join(IReadOnlyList<string> ids) => Did.Add("join");
        public void Prepare(Who who, string? project) => Did.Add("prepare");
    }

    [Fact]
    public void The_recruiter_is_offered_where_a_chat_can_start() => With(async (store, service) =>
    {
        Assert.False(store.OffersRecruiter);
        var starts = new Starts();
        store.StartsWork = starts;
        Assert.True(store.OffersRecruiter);
        store.Open(new Screen.Start(StartPlace.Anywhere));
        await store.ChatWithRecruiter();
        store.Open(new Screen.Inbox());
        await store.ChatWithRecruiter();
        Assert.Equal(["recruit recruiter", "chat recruiter"], starts.Did);
        // Without an Agent there is nobody to talk with yet: they are opened, to give them one.
        service.Says("/api/setup", """{"employees":[{"id":"recruiter","name":"招聘顾问","unavailable":"没有绑定 Agent"}]}""");
        await store.LoadSetup();
        await store.ChatWithRecruiter();
        Assert.Equal((2, "没有绑定 Agent", "recruiter", true), (starts.Did.Count, store.Toast, store.SettingsEmployee, store.ShowingSettings));
    });

    [Fact]
    public void A_picture_is_read_once_for_each_version() => With(async (store, service) =>
    {
        List<string> told = [];
        store.Pictures.Changed += told.Add;
        void Lives(string hash) => service.Says("/api/setup", $$"""{"employees":[{"id":"lin","avatar":"{{hash}}"},{"id":"han"}]}""");
        service.Says("/api/employees/lin/avatar", "one");
        Lives("a");
        await store.LoadSetup();
        await Until(() => store.Pictures.Of("lin") is not null, "the picture");
        await store.LoadSetup();
        await Task.Delay(50);
        Assert.Equal(1, service.Count("GET /api/employees/lin/avatar"));
        Assert.Null(store.Pictures.Of("han"));
        service.Says("/api/employees/lin/avatar", "two");
        Lives("b");
        await store.LoadSetup();
        await Until(() => store.Pictures.Of("lin")?.SequenceEqual("two"u8.ToArray()) == true, "the new one");
        // One that cannot be read leaves the one there was; one taken away goes.
        service.Says("/api/employees/lin/avatar", "{}", HttpStatusCode.NotFound);
        Lives("c");
        await store.LoadSetup();
        await Task.Delay(50);
        Assert.NotNull(store.Pictures.Of("lin"));
        Assert.Empty(store.Problems);
        Lives("");
        await store.LoadSetup();
        Assert.Null(store.Pictures.Of("lin"));
        Assert.Equal(["lin", "lin", "lin"], told);
    });

    [Fact]
    public void The_minutes_offered_keep_the_one_chosen()
    {
        Assert.Equal(12, Clock.Minutes(10).Count);
        Assert.Equal([0, 5, 7, 10], Clock.Minutes(7).Take(4));
    }
}
