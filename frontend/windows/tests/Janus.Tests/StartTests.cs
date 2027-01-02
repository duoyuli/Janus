using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;

namespace Janus.Tests;

public sealed class StartTests
{
    private static async Task<(FakeService, AppStore)> Service()
    {
        var service = new FakeService();
        service.Says("/api/setup", """
            {"agents":[{"id":"codex"},{"id":"pi"}],"employees":[{"id":"zhou","name":"小周"},{"id":"gone","name":"旧人","archived":true}],"presets":[],
             "projects":[{"id":"ledger","name":"账本","who":{"agent":"pi"}},{"id":"site","name":"官网","who":{"agent":"codex"}}],"defaultWho":{"agent":"codex"},"defaultProject":"ledger"}
            """);
        service.Says("/api/start/draft", """{"problems":[],"controls":[]}""");
        service.Says("/api/start", """{"id":"s1","owner":"solo"}""");
        var root = service.Store();
        await root.LoadSetup();
        return (service, root);
    }

    private static Who Employee(string id) => new Who.Single(new(One.Kind.Employee, id));
    private static readonly Who Codex = new Who.Single(new(One.Kind.Agent, "codex")), Pi = new Who.Single(new(One.Kind.Agent, "pi"));

    /// <summary>Until one is picked it starts in the project the server names, wherever the person put that in their list.</summary>
    [Fact]
    public void Sorting_the_projects_does_not_change_where_it_starts() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        service.Says("/api/setup", """{"projects":[{"id":"site","name":"官网","who":{"agent":"codex"}},{"id":"ledger","name":"账本","who":{"agent":"pi"}}],"defaultProject":"ledger"}""");
        await root.LoadSetup();
        Assert.Equal(("site", "ledger"), (root.Projects[0].Id, new StartStore(root, new(root)).Project?.Id));
        service.Says("/api/setup", """{"projects":[],"defaultProject":null}""");
        await root.LoadSetup();
        Assert.Null(new StartStore(root, new(root)).Project);
    });

    [Fact]
    public void Who_does_it_follows_the_project_until_someone_is_picked() => OneThread.Run(async () =>
    {
        var (_, root) = await Service();
        var start = new StartStore(root, new(root));
        Assert.Equal(("ledger", Pi), (start.Project?.Id, start.Who));
        start.PickWho(Employee("zhou"));
        Assert.Equal(Employee("zhou"), start.Who);
        start.PickProject("site");
        Assert.Equal(("site", Codex), (start.Project?.Id, start.Who));
        start.PickProject(null);
        Assert.Equal((null, Codex), (start.Project?.Id, start.Who));
        // The last temporary chat's comes back; one out of use does not.
        start.PickWho(Employee("zhou"));
        var next = new StartStore(root, new(root));
        next.PickProject(null);
        Assert.Equal(Employee("zhou"), next.Who);
        start.PickWho(Employee("gone"));
        Assert.Equal(Codex, start.Who);
        start.Enter(new("ledger"));
        Assert.Equal("ledger", start.Project?.Id);
        start.Enter(StartPlace.InNone);
        Assert.Null(start.Project);
    });

    [Fact]
    public void Starting_opens_what_was_started_and_empties_the_page() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        var start = new StartStore(root, new(root));
        start.Enter(new("ledger"));
        Assert.NotNull(start.Hindrance);
        start.Text = "理一理账";
        start.PickControl("model", "big");
        await start.Start();
        Assert.Equal(new Screen.Record("s1", Owner.Solo), root.Screen);
        Assert.Equal("", start.Text);
        var sent = service.Sent.Single(s => s.Path == "/api/start").Body;
        Assert.Equal(Json.Parse("""{"who":{"agent":"pi"},"project":"ledger","controls":{"model":"big"},"text":"理一理账"}"""), sent);
    });

    [Fact]
    public void Files_are_offered_only_in_a_project() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        service.Says("/api/start/suggest", """{"rows":[{"label":"@src/main.rs","detail":"","completion":"看一下@src/main.rs 的开头","caret":16}]}""");
        var start = new StartStore(root, new(root)) { Writing = TimeSpan.FromMilliseconds(1) };
        start.Enter(new("ledger"));
        start.Suggestions.Stand(new("看一下@mai的开头", 7));
        start.Text = "看一下@mai的开头";
        await OneThread.Until(() => start.Suggestions.Rows.Count == 1, "the file");
        Assert.Equal(Json.Parse("""{"project":"ledger","draft":"看一下@mai","after":"的开头"}"""), service.Sent.Last(s => s.Path == "/api/start/suggest").Body);
        start.Suggestions.Accept();
        Assert.Equal(("看一下@src/main.rs 的开头", 16), (start.Text, start.Suggestions.At(start.Text)));

        // Another project is asked for its own; without one nothing is.
        start.Text = "看@";
        await OneThread.Until(() => start.Suggestions.Now is not null, "the files again");
        start.Enter(new("site"));
        Assert.Empty(start.Suggestions.Rows);
        await OneThread.Until(() => service.Sent.Any(s => s.Body["project"].Str == "site" && s.Path == "/api/start/suggest"), "the other project's");
        start.Enter(StartPlace.InNone);
        var before = service.Count("POST /api/start/suggest");
        start.Text = "看@m";
        await Task.Delay(50);
        Assert.Empty(start.Suggestions.Rows);
        Assert.Equal(before, service.Count("POST /api/start/suggest"));
    });

    /// <summary>The service as it answers while Codex is out of quota and Claude could take over: it suggests that until it is told otherwise.</summary>
    private static async Task<(FakeService, StartStore)> OutOfQuota()
    {
        var (service, root) = await Service();
        service.Answers["/api/start/draft"] = _ =>
        {
            var told = service.Sent.Last().Body["swap"];
            return (HttpStatusCode.OK, Json.Of(("quota", Json.Parse("""[{"agent":{"id":"codex","name":"Codex"},"instead":{"agent":"claude","name":"Claude"},"line":"Codex 照旧用","swappedLine":"这次先用 Claude"}]""")),
                ("swap", told.IsNull ? Json.Of(("codex", "claude")) : told)).ToString());
        };
        return (service, new(root, new(root)) { Text = "做" });
    }

    private static Json Started(FakeService service) => service.Sent.Last(s => s.Path == "/api/start").Body["swap"];

    [Fact]
    public void An_Agent_out_of_quota_is_said_and_can_be_stayed_on() => OneThread.Run(async () =>
    {
        var (service, start) = await OutOfQuota();
        start.Enter(new("site"));
        await OneThread.Until(() => start.Draft is not null, "what the server says");
        var q = start.Draft!.Quota.Single();
        Assert.Equal((true, "Codex", "Claude", "Codex 照旧用", "这次先用 Claude"), (start.Swapped(q), q.Name, q.InsteadName, q.Line, q.SwappedLine));
        start.TurnSwap(q);
        await OneThread.Until(() => !start.Swapped(q), "to stay on Codex");
        start.TurnSwap(q);
        await OneThread.Until(() => start.Swapped(q), "Claude again");
        start.TurnSwap(q);
        await OneThread.Until(() => !start.Swapped(q), "to stay on Codex");
        await start.Start();
        Assert.Equal(Json.Of(), Started(service));

        // The next one is asked about anew.
        start.Enter(new("site"));
        await OneThread.Until(() => start.Swapped(q), "the suggestion");
        start.Text = "再做";
        await start.Start();
        Assert.Equal(Json.Of(("codex", "claude")), Started(service));
    });

    [Fact]
    public void Another_Agent_stands_in_only_when_the_page_said_so() => OneThread.Run(async () =>
    {
        var (service, start) = await OutOfQuota();
        start.PickProject("site");
        await start.Start();
        Assert.True(Started(service).IsNull);
    });

    [Fact]
    public void What_the_server_says_is_in_the_way_keeps_it_from_starting() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        service.Says("/api/start/draft", """{"problems":[{"text":"Codex 还没登录"}]}""");
        var start = new StartStore(root, new(root)) { Text = "做" };
        await start.Start();
        Assert.Equal("Codex 还没登录", start.Hindrance);
        Assert.Equal(0, service.Count("POST /api/start"));

        service.Says("/api/start/draft", """{"problems":[]}""");
        service.Says("/api/start", """{"message":"磁盘满了"}""", HttpStatusCode.BadRequest);
        await start.ReadDraft();
        await start.Start();
        Assert.Equal(("没有开始", "磁盘满了"), (root.Problems.Single().Problem.Context, root.Problems.Single().Problem.Title));
        Assert.Equal(("做", false), (start.Text, start.Starting));

        // Started after all, that it did not is no longer said; what else went wrong is.
        root.Fail(new Problem("别的没做成"));
        service.Says("/api/start", """{"id":"r","owner":"run"}""");
        await start.Start();
        Assert.Equal(("", "别的没做成"), (start.Text, root.Problems.Single().Problem.Title));
    });

    [Fact]
    public void A_project_is_made_of_a_folder_a_repository_or_a_name() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        service.Says("/api/projects/inspect", """{"exists":false,"text":"没有这个文件夹"}""");
        service.Says("/api/setup/projects", """{"id":"new"}""");
        var made = new NewProject(root) { Pause = TimeSpan.FromMilliseconds(5) };
        Assert.Equal((new One(One.Kind.Agent, "codex"), "先选一个文件夹"), (made.Who, made.Missing));
        made.Path = "~/nowhere";
        await OneThread.Until(() => made.Found is not null, "what is there");
        Assert.Equal("这个文件夹不存在", made.Missing);
        await made.Save();
        Assert.DoesNotContain(service.Sent, s => s.Path == "/api/setup/projects");

        service.Says("/api/projects/inspect", """{"exists":true,"text":"Git 仓库"}""");
        made.Path = "~/code";
        await OneThread.Until(() => made.Found is { Exists: true }, "the folder");
        root.Show(new NewProjectSheet());
        await made.Save();
        Assert.Equal((new Screen.Start(new("new")), (Sheet?)null), (root.Screen, root.Sheet));

        made.From = NewProject.Source.Git;
        Assert.Equal("先填仓库地址", made.Missing);
        made.Url = "https://example.com/a.git";
        await made.Save();
        made.From = NewProject.Source.Empty;
        made.Name = "笔记";
        await made.Save();
        var bodies = service.Sent.Where(s => s.Path == "/api/setup/projects").Select(s => s.Body).ToList();
        Assert.Equal(("~/code", Codex.Json), (bodies[0]["path"].Str, bodies[0]["who"]));
        // Where they go is written whole, as Windows has it.
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        Assert.Equal(Json.Of(("git", Json.Of(("url", "https://example.com/a.git"), ("into", home)))), bodies[1]["from"]);
        Assert.Equal(Json.Of(("new", Json.Of(("name", "笔记"), ("into", home)))), bodies[2]["from"]);

        service.Says("/api/setup/projects", """{"message":"选一下默认交给哪个 Agent"}""", HttpStatusCode.BadRequest);
        root.Show(new NewProjectSheet());
        await made.Save();
        Assert.Equal(("选一下默认交给哪个 Agent", "new-project", "new-project"), (Assert.Single(root.Problems).Problem.Title, root.Problems[0].Sheet, root.Sheet?.Id));
        made.Who = made.Who;
        Assert.Single(root.Problems);
        made.Who = null;
        Assert.Empty(root.Problems);
    });

    [Fact]
    public void A_new_project_takes_the_default_once_there_is_one_and_keeps_who_was_picked() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        var (codex, pi) = (new One(One.Kind.Agent, "codex"), new One(One.Kind.Agent, "pi"));
        async Task Say(string who)
        {
            service.Says("/api/setup", $$"""{"agents":[{"id":"codex"},{"id":"pi"}],"defaultWho":{{who}}}""");
            await root.LoadSetup();
        }
        await Say("null");
        root.Show(new NewProjectSheet());
        var (left, picked) = (new NewProject(root), new NewProject(root));
        Assert.Null(left.Who);
        picked.Who = pi;
        service.Says("/api/setup/projects", """{"message":"选一下默认交给哪个 Agent"}""", HttpStatusCode.BadRequest);
        left.Path = "~/code";
        await left.Save();
        left.Default();
        Assert.Equal((null, 1), (left.Who, root.Problems.Count));

        await Say("""{"agent":"codex"}""");
        left.Default();
        picked.Default();
        // Why it could not be made was that nobody was picked.
        Assert.Equal((codex, pi, 0), (left.Who, picked.Who, root.Problems.Count));
        await Say("""{"agent":"pi"}""");
        left.Default();
        Assert.Equal(codex, left.Who);
    });

    [Fact]
    public void Other_pages_start_a_chat_or_the_start_page_with_someone() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        service.Says("/api/start", """{"id":"c1","owner":"solo"}""");
        var records = new RecordStore(root);
        var start = new StartStore(root, records) { Text = "整理账本" };
        await start.Recruit(new(One.Kind.Employee, "zhou"));
        Assert.Equal(new Screen.Record("c1", Owner.Solo), root.Screen);
        Assert.Contains("整理账本", records.Shown!.Lead.Draft);
        Assert.Equal(("整理账本", Employee("zhou").Json), (start.Text, service.Sent.Last(s => s.Path == "/api/start").Body["who"]));

        start.Prepare(Codex, "ledger");
        Assert.Equal((new Screen.Start(new("ledger")), Codex, "ledger"), (root.Screen, start.Who, start.Project?.Id));
        records.Close();
    });

    /// <summary>项目主控 straight from a project: the start page there, set to it, the caret in the box even where that page is shown already, and nothing started. Gone from the setup, it is offered nowhere.</summary>
    [Fact]
    public void The_project_hub_is_one_click_away_in_a_project() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        Assert.Null(root.ProjectHub);
        var records = new RecordStore(root);
        var start = new StartStore(root, records) { Text = "整理账本" };
        root.StartsWork = start;
        Assert.Null(root.ProjectHub);
        service.Says("/api/setup", """{"employees":[{"id":"project-hub","name":"小林","fixed":true}],"projects":[{"id":"ledger","name":"账本","who":{"agent":"codex"}}],"projectHub":{"employee":"project-hub","line":"说要什么","talk":"和小林聊"}}""");
        await root.LoadSetup();
        Assert.Equal(new ProjectHub("project-hub", "说要什么", "和小林聊"), root.ProjectHub);
        var written = 0;
        start.Prepared += () => written++;
        root.Talk(root.ProjectHub!, "ledger");
        root.Talk(root.ProjectHub!, "ledger");
        Assert.Equal((new Screen.Start(new("ledger")), new Who.Single(new(One.Kind.Employee, "project-hub")), "ledger", "整理账本", 2), (root.Screen, start.Who, start.Project?.Id, start.Text, written));
        Assert.DoesNotContain(service.Sent, s => s.Path == "/api/start");
        service.Says("/api/setup", """{"employees":[],"projects":[],"projectHub":null}""");
        await root.LoadSetup();
        Assert.Null(root.ProjectHub);
        records.Close();
    });

    /// <summary>Someone was missing: 招聘顾问 is asked, and who it makes joins what was being put together, back where that was.</summary>
    [Fact]
    public void Who_the_recruiter_makes_joins_what_was_about_to_start() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        service.Says("/api/solos/s1", """{"run":{},"seq":1,"live":true}""");
        service.Says("/api/solos/s1/view", """{"seq":1,"live":true}""");
        var records = new RecordStore(root);
        var start = new StartStore(root, records);
        root.Open(new Screen.Start(StartPlace.Anywhere));
        start.PickProject("site");
        start.Text = "做个网店";
        await start.Recruit(new(One.Kind.Employee, "zhou"));
        Assert.Equal((true, false), (start.Recruits("s1"), start.Recruits("s2")));
        Assert.Contains("做个网店", records.Shown!.Lead.Draft, StringComparison.Ordinal);

        service.Says("/api/setup", """
            {"agents":[{"id":"codex"}],"employees":[{"id":"zhou","name":"小周"},{"id":"new","name":"文案"}],"presets":[],"leads":[{"agent":"codex"}],
             "projects":[{"id":"ledger","name":"账本","who":{"agent":"codex"}},{"id":"site","name":"官网","who":{"agent":"codex"}}]}
            """);
        await root.LoadSetup();
        start.PickProject("ledger");
        start.Join(["new"]);
        var (codex, made) = (new One(One.Kind.Agent, "codex"), new One(One.Kind.Employee, "new"));
        Assert.Equal((new Screen.Start(StartPlace.Anywhere), "site", "做个网店", false), (root.Screen, start.Project?.Id, start.Text, start.Recruits("s1")));
        Assert.Equal(new Who.Team(new(codex, [new(codex), new(made)])), start.Who);
        records.Close();
    });

    private static readonly One Zhou = new(One.Kind.Employee, "zhou"), Han = new(One.Kind.Employee, "han"), Lin = new(One.Kind.Employee, "lin"), Agent = new(One.Kind.Agent, "codex");

    /// <summary>小周 and 韩松 cannot lead; 林舟 and Codex can. 两人组 is 林舟 and Codex.</summary>
    private static async Task<(FakeService, AppStore, StartStore)> Several()
    {
        var (service, root) = await Service();
        service.Says("/api/setup", Saved("查资料"));
        await root.LoadSetup();
        return (service, root, new(root, new(root)) { Text = "做个网店", Images = [Attachment.Of([0x89, 0x50, 0x4E, 0x47], "a.png")!] });
    }

    private static string Saved(string job) => $$$"""
        {"agents":[{"id":"codex","name":"Codex"}],"employees":[{"id":"zhou","name":"小周"},{"id":"han","name":"韩松"},{"id":"lin","name":"林舟"}],"leads":[{"employee":"lin"},{"agent":"codex"}],"limits":{"clones":3},
         "presets":[{"id":"duo","name":"两人组","lead":{"employee":"lin"},"seats":[{"employee":"lin"},{"agent":"codex","job":"{{{job}}}"}]}],
         "projects":[{"id":"ledger","name":"账本","who":{"agent":"codex"}},{"id":"site","name":"官网","who":{"agent":"codex"}}]}
        """;

    private static Crew Crew(StartStore start) => Assert.IsType<Who.Team>(start.Who).Crew;

    [Fact]
    public void A_team_is_put_together_from_whoever_is_picked() => OneThread.Run(async () =>
    {
        var (_, _, start) = await Several();
        start.Enter(new("ledger"));
        start.PickWho(Employee("zhou"));
        // Closing the list with nobody picked leaves the one there was.
        start.Gather();
        start.Team.Toggle(Zhou);
        Assert.Equal((Employee("zhou"), null, false), (start.Who, start.Hindrance, start.Keepable));
        start.Team.Toggle(Han);
        Assert.Equal((null, 2, "队伍里要有一位能当负责人的", false), (Crew(start).Lead, Crew(start).Seats.Count, start.Hindrance, start.Keepable));
        await start.Start();
        Assert.Equal("做个网店", start.Text);
        start.Team.Toggle(Agent);
        start.Team.Toggle(Lin);
        Assert.Equal((Agent, null), (Crew(start).Lead, start.Hindrance));
        start.Team.Lead(Zhou);
        Assert.Equal(Agent, Crew(start).Lead);
        start.Team.Lead(Lin);
        start.Team.Job(Agent, "对账");
        start.Team.Clones(Han, 2);
        Assert.Equal(Lin, Crew(start).Lead);
        // Elsewhere and back: what was written, the picture and the team stay.
        start.Enter(new("ledger"));
        Assert.Equal((4, "做个网店", 1), (Crew(start).Seats.Count, start.Text, start.Images.Count));
        start.Team.Toggle(Lin);
        Assert.Equal(Agent, Crew(start).Lead);
        start.Team.Toggle(Agent);
        start.Team.Toggle(Han);
        Assert.Equal(Employee("zhou"), start.Who);
        // Where a project can be picked, another one follows its own; a temporary chat is with one person.
        start.Enter(StartPlace.Anywhere);
        start.PickProject("ledger");
        start.Team.Toggle(Lin);
        Assert.IsType<Who.Team>(start.Who);
        start.PickProject("site");
        Assert.Equal((Codex, "做个网店", 1), (start.Who, start.Text, start.Images.Count));
        start.PickProject(null);
        Assert.False(start.Who is Who.Team or Who.Preset);
    });

    [Fact]
    public void The_team_is_sent_as_it_was_put_together() => OneThread.Run(async () =>
    {
        var (service, _, start) = await Several();
        service.Says("/api/start", """{"id":"r1","owner":"run"}""");
        start.Enter(new("ledger"));
        start.PickWho(Employee("zhou"));
        start.Team.Toggle(Lin);
        start.Team.Clones(Zhou, 2);
        await start.Start();
        Assert.Equal(Json.Parse("""{"team":{"lead":{"employee":"lin"},"seats":[{"employee":"zhou","clones":2},{"employee":"lin"}]}}"""), service.Sent.Last(s => s.Path == "/api/start").Body["who"]);
        Assert.Equal(("", Codex), (start.Text, start.Who));
    });

    /// <summary>Another at work in the folder means a copy: the page asks again, and not for what changes nothing of that.</summary>
    [Fact]
    public void What_the_server_says_is_asked_again_when_something_else_begins() => OneThread.Run(async () =>
    {
        var (service, root) = await Service();
        var start = new StartStore(root, new(root));
        await start.ReadDraft();
        var before = service.Count("POST /api/start/draft");
        string Sidebar(string label, int waiting) => $$"""{"projects":[{"id":"ledger","waiting":{{waiting}},"records":[{"id":"r1","label":{"text":"{{label}}"},"atWork":true}]}]}""";
        service.Says("/api/sidebar", Sidebar("推进中", 0));
        service.Says("/api/start/draft", """{"problems":[],"place":{"folder":"/work/ledger","copy":true,"line":"在副本里改"}}""");
        await root.LoadSidebar();
        start.OthersMoved();
        await OneThread.Until(() => start.Draft?.Place is { Copy: true }, "it says a copy");
        service.Says("/api/sidebar", Sidebar("推进中", 1));
        await root.LoadSidebar();
        start.OthersMoved();
        await Task.Delay(200);
        Assert.Equal(before + 1, service.Count("POST /api/start/draft"));
    });

    [Fact]
    public void What_the_server_says_is_asked_once_the_person_stops_for_a_moment() => OneThread.Run(async () =>
    {
        var (service, _, start) = await Several();
        start.Enter(new("site"));
        start.PickWho(new Who.Preset("duo"));
        await OneThread.Until(() => start.Draft is not null, "what the server says");
        var before = service.Count("POST /api/start/draft");
        start.Team.Job(Agent, "对");
        start.Team.Job(Agent, "对账");
        start.Team.Job(Agent, "对账单");
        await OneThread.Until(() => service.Count("POST /api/start/draft") > before, "the next");
        Assert.Equal((before + 1, "对账单"), (service.Count("POST /api/start/draft"), service.Sent.Last().Body["who"]["team"]["seats"][1]["job"].Str));
    });

    [Fact]
    public void Staying_on_an_Agent_out_of_quota_outlasts_a_word_in_the_team_but_not_another_person() => OneThread.Run(async () =>
    {
        var (service, _, start) = await Several();
        service.Says("/api/start/draft", """{"quota":[{"agent":{"id":"codex","name":"Codex"},"instead":{"agent":"claude","name":"Claude"}}],"swap":{"codex":"claude"}}""");
        start.Enter(new("site"));
        start.PickWho(new Who.Preset("duo"));
        await start.ReadDraft();
        start.TurnSwap(start.Draft!.Quota.Single());
        start.Team.Job(Agent, "对账");
        await start.ReadDraft();
        Assert.Equal(Json.Of(), service.Sent.Last().Body["swap"]);
        start.Team.Toggle(Han);
        await start.ReadDraft();
        Assert.True(service.Sent.Last().Body["swap"].IsNull);
    });

    [Fact]
    public void A_preset_changed_for_this_once_goes_back_or_is_saved() => OneThread.Run(async () =>
    {
        var (service, root, start) = await Several();
        start.Enter(new("site"));
        start.PickWho(new Who.Preset("duo"));
        Assert.Equal(("两人组", false), (start.From?.Name, start.Altered));
        start.Team.Job(Agent, "对账");
        Assert.Equal(("duo", true), (Crew(start).Preset, start.Altered));
        start.Undo();
        Assert.Equal((new Who.Preset("duo"), "查资料"), (start.Who, start.Team.Crew.Seats[1].Job));

        // Refused, the change stays.
        start.Team.Job(Agent, "对账");
        service.Says("/api/setup/presets", """{"message":"磁盘满了"}""", HttpStatusCode.BadRequest);
        await start.UpdatePreset();
        Assert.Equal((true, "对账"), (start.Altered, Crew(start).Seats[1].Job));
        Assert.Single(root.Problems);
        service.Says("/api/setup/presets", """{"id":"duo"}""");
        service.Says("/api/setup", Saved("对账"));
        await start.UpdatePreset();
        Assert.Equal((new Who.Preset("duo"), false), (start.Who, start.Altered));

        // As a team of its own it is no preset, though the people are the same; kept as one, work goes to that.
        start.Gather();
        Assert.Equal((null, false, true), (start.From, start.Altered, start.Keepable));
        start.Keep();
        var sheet = Assert.IsType<PresetSheet>(root.Sheet);
        Assert.Equal(("", Crew(start)), (sheet.PresetId, sheet.Crew));
        sheet.Saved!("duo");
        Assert.Equal(new Who.Preset("duo"), start.Who);
        start.Gather();
        start.Team.Toggle(Han);
        sheet.Saved!("duo");
        Assert.Equal(3, Crew(start).Seats.Count);
    });

    [Fact]
    public void What_is_in_the_way_opens_where_it_is_put_right() => OneThread.Run(async () =>
    {
        var (_, root) = await Service();
        root.SettingsPeople = AppStore.PeoplePane.Presets;
        root.WayTo(new("Codex 还没登录", "去检查", "agents"))!();
        Assert.Equal((true, SettingsTab.Agents, AppStore.PeoplePane.Presets), (root.ShowingSettings, root.SettingsTab, root.SettingsPeople));
        root.WayTo(new("还没绑 Agent：小周", "打开数字员工设置", "employees"))!();
        Assert.Equal((SettingsTab.Employees, AppStore.PeoplePane.Employees), (root.SettingsTab, root.SettingsPeople));
        Assert.Null(root.WayTo(new("以后的服务说的", "去看看", "elsewhere")));
        Assert.Null(root.WayTo(new("没有去处", null, null)));
    });
}
