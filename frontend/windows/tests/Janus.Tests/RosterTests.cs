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
        {"agents":[{"id":"claude","name":"Claude Code","kind":"claude"},{"id":"pi","name":"Pi","kind":"pi","unavailable":"还没检查过"}],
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

    [Fact]
    public void People_are_searched_by_name_in_either_language_and_by_duty() => With(store =>
    {
        var search = new PeopleSearch(store, one => one == Han);
        var all = search.Now;
        Assert.Equal(["Claude Code", "Pi"], all.Agents.Select(r => r.Person.Name));
        Assert.Equal(["林舟", "韩松", "招聘顾问"], all.Employees.Select(r => r.Person.Name));
        // One that cannot work says why and cannot be picked; one already picked can still be let go.
        Assert.Equal(("还没检查过", false), (all.Agents[1].Detail, all.Agents[1].Enabled));
        Assert.Equal(("没有绑定 Agent", true, true), (all.Employees[1].Detail, all.Employees[1].On, all.Employees[1].Enabled));
        Assert.False(search.Searchable);
        search.Query = " zhou ";
        Assert.Equal(["林舟"], search.Now.Employees.Select(r => r.Person.Name));
        search.Query = "审";
        Assert.Equal(["韩松"], search.Now.Employees.Select(r => r.Person.Name));
        search.Query = "没有";
        Assert.Equal("没有这样的人。", search.Now.Nobody);
        Assert.Equal(["林舟"], new PeopleSearch(store, _ => false, leads: true).Now.Employees.Select(r => r.Person.Name));
    });

    [Fact]
    public void A_long_list_shows_the_first_until_the_rest_is_asked_for() => With((store, _) =>
    {
        var search = new PeopleSearch(store, _ => false);
        Assert.True(search.Searchable);
        Assert.Equal((6, 3, "常用的数字员工"), (search.Now.Employees.Count, search.Now.Rest, search.Now.EmployeesTitle));
        search.Query = "同事";
        Assert.Equal((9, 0, "数字员工"), (search.Now.Employees.Count, search.Now.Rest, search.Now.EmployeesTitle));
        search.Query = "";
        search.All = true;
        Assert.Equal((9, 0), (search.Now.Employees.Count, search.Now.Rest));
        return Task.CompletedTask;
    }, $$"""{"employees":[{{string.Join(',', Enumerable.Range(1, 9).Select(n => $$"""{"id":"e{{n}}","name":"同事 {{n}}"}"""))}}]}""");

    [Fact]
    public void With_nobody_at_all_it_says_where_to_begin() => With((store, _) =>
    {
        Assert.Equal("还没有能选的人，先在设置里接入一个 Agent。", new PeopleSearch(store, _ => false).Now.Nobody);
        return Task.CompletedTask;
    }, "{}");

    [Fact]
    public void A_team_keeps_its_lead_and_finds_another_when_they_go() => With(store =>
    {
        var draft = new CrewDraft(store, Crew.Empty);
        draft.Toggle(Han);
        Assert.Null(draft.Crew.Lead);
        draft.Toggle(Pi);
        Assert.True(draft.WantsLead);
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
