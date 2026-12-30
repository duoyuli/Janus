using Janus.Base;
using Janus.State;
using Janus.Wire;

namespace Janus.Tests;

public sealed class TeamTests
{
    /// <summary>A minute of work, an hour in which nobody worked drawn as half a minute, then half a minute more.</summary>
    private static readonly TeamView Task = new(Json.Parse("""
        {"run":{"status":"running","paused":true,"goal":"做账本","goalNow":"做账本，带导出"},"actions":{"resume":{"ok":true},"pause":{"ok":false,"why":"已经暂停了"}},
         "timeline":{"from":0,"to":3690000,"now":3690000,"line":"1 人在做","ticks":[{"at":0,"label":"10:00"},{"at":1000,"label":"10:01"}],
           "gaps":[{"from":60000,"to":3660000,"shown":30000,"label":"停了 1 小时"}],
           "tracks":[{"member":"lead","name":"林舟","segments":[{"title":"规划","startedAt":0,"endedAt":60000,"state":"done"}]},
                     {"member":"han","name":"韩松","segments":[
                       {"subtask":"T1","attempt":1,"title":"表结构","startedAt":0,"endedAt":30000,"state":"done","pill":{"text":"进行中","tone":"blue"}},
                       {"subtask":"T1","attempt":1,"title":"表结构","startedAt":30000,"endedAt":60000,"state":"waiting","pill":{"text":"等你审批","tone":"amber"}},
                       {"subtask":"T1","attempt":2,"title":"表结构","startedAt":3660000,"state":"来自以后"}]}]},
         "subtasks":[{"id":"T1","title":"表结构","member":"han","attemptLabel":"第 2 次","pill":{"text":"进行中","tone":"blue"},"accept":["能建表"],
                      "attempts":[{"n":1,"pill":{"text":"失败","tone":"red"},"problem":{"title":"超时"}},{"n":2}]}],
         "members":[{"id":"lead","lead":true},{"id":"han","line":"在做 T1","stats":"本次 0/1"}],
         "page":{"subtasks":{"T1":{"downstream":["T2"],"issues":[{"id":"I1","text":"漏了一处"}],"env":[{"label":"目录","value":"repo"}]}}}}
        """));

    [Fact]
    public void A_task_is_read_with_its_work_its_people_and_what_can_be_done()
    {
        Assert.Equal((true, "做账本，带导出", false), (Task.Paused, Task.Goal, Task.Waits));
        Assert.Equal((true, false, "已经暂停了"), (Task.May("resume"), Task.May("pause"), Task.WhyNot("pause")));
        Assert.False(Task.May("cancel"));
        var one = Task.Subtask("T1")!;
        Assert.Equal(("第 2 次 · 进行中", "超时"), (one.Standing, one.Tries[0].Problem?.Title));
        Assert.Equal(["T2"], Task.Page("T1").Downstream);
        Assert.Equal("在做 T1 · 本次 0/1", Task.Line("han")!.Doing);
        Assert.Null(Task.Subtask("T9"));
        // An issue is looked at on the subtask it was found in.
        Assert.Equal(("T1", null), (Task.IssueIn("I1"), Task.IssueIn("I9")));
    }

    [Theory]
    [InlineData("""{"run":{"status":"queued"}}""", true)]
    [InlineData("""{"run":{"status":"cancelled"}}""", true)]
    [InlineData("""{"run":{"status":"cancelled"},"members":[{"id":"lead"}]}""", false)]
    [InlineData("""{"run":{"status":"running"}}""", false)]
    public void Only_one_nobody_started_has_no_conversation(string view, bool waits) => Assert.Equal(waits, new TeamView(Json.Parse(view)).Waits);

    [Fact]
    public void A_long_rest_takes_only_what_it_is_shown_as()
    {
        var lanes = new Lanes(Task.Timeline!, 1200);
        Assert.Equal([0, 600, 900, 1200], new double[] { 0, 60000, 3660000, 3690000 }.Select(at => Math.Round(lanes.X(at), 6)));
        // One that began just before the end is still seen, inside the lanes.
        Assert.Equal([600, 1196], new double[] { 60000, 3689999 }.Select(at => Math.Round(lanes.Begin(at, 4), 6)));
        // Past what was read, the present waits at its end.
        Assert.Equal(1200, lanes.Present(9e9));
        Assert.Null(new Lanes(Task.Timeline! with { Live = false }, 1200).Present(0));
        // The second tick would touch the first.
        Assert.Equal(["停了 1 小时", "10:00"], lanes.Labels().Select(l => l.Text));
        // Narrow, the rest has no room for its words.
        Assert.DoesNotContain("停了 1 小时", new Lanes(Task.Timeline!, 200).Labels().Select(l => l.Text));
    }

    [Fact]
    public void Work_is_handed_out_once_for_each_try()
    {
        var track = Task.Timeline!.Tracks[1];
        Assert.Equal([true, false, true], Lanes.Blocks(track).Select(b => b.HandedOut));
        Assert.Equal(("han", 2), Lanes.Newest(Task.Timeline, "T1"));
        Assert.Null(Lanes.Newest(Task.Timeline, "T9"));
        // A state from a later service is drawn as work that is over.
        Assert.Equal(Timeline.States.Done, track.Segments[2].State);
    }
}

public sealed class TeamRecordTests
{
    private static readonly Usage Spent = Usage.Of(Json.Parse("""
        {"run":{"durationMs":60000},"words":{"card":["1,200 token","耗时 1 分"],"voice":["1200 token","耗时 1 分"],"elapsed":1,"rows":[{"label":"子任务","value":"2 分"}],"sessions":"2 个会话","members":[{"id":"han","text":"600"}]}}
        """));

    [Fact]
    public void The_time_of_a_task_counts_on_only_while_it_works()
    {
        Assert.Equal("1/3 · 1,200 token · 耗时 1 分", Spent.Total("1/3", 9e9, null).Line);
        Assert.Contains("2 分", Spent.Total(null, 121000, 1000).Line, StringComparison.Ordinal);
        // A clock set back does not take away what is on record.
        Assert.Equal(Spent.Total(null, 61000, 1000).Line, Spent.Total(null, 0, 1000).Line);
    }

    [Fact]
    public void What_happened_to_a_subtask_is_read_with_what_the_app_does_not_know()
    {
        var page = new SubtaskPage(Json.Parse("""{"trace":[{"seq":1,"attempt":{"title":"尝试 1"},"mark":{"icon":"start"}},{"seq":2,"mark":{"icon":"来自以后","tone":"red"},"detail":{"kind":"来自以后","text":"x"}}]}"""));
        Assert.Equal(("尝试 1", null), (page.Trace[0].Try?.Title, page.Trace[1].Try));
        Assert.Equal((Tone.Red, Trace.Shows.Note), (page.Trace[1].Tone, page.Trace[1].Under!.Kind));
        var post = new Post(Json.Parse("""{"kind":"来自以后","text":"一行"}"""));
        Assert.Equal((Post.Kinds.Note, "一行"), (post.Kind, post.Text));
    }

    private static (FakeService Service, RecordModel Run) Open()
    {
        var service = new FakeService();
        service.Says("/api/runs/r1", """
            {"seq":7,"live":true,"run":{"snapshot":{"members":[{"id":"lead","name":"林舟","lead":true,"employee":"lin"},{"id":"han","employee":"han","name":"韩松"},{"id":"han-2","employee":"han"},
              {"id":"cc","agent":"other","ownAgent":"claude","duty":"写测试"},{"id":"su","employee":"su"}]}}}
            """);
        service.Says("/api/runs/r1/view", """{"seq":7,"live":true,"run":{"start":1},"atWork":true,"members":[{"id":"lead","lead":true},{"id":"su","left":true}]}""");
        service.Says("/api/runs/r1/usage", """{"run":{},"words":{"card":["1 token"],"elapsed":9}}""");
        service.Says("/api/runs/r1/actions", "{}");
        return (service, new(service.Store(), "r1", Owner.Run) { Burst = TimeSpan.Zero, Spacing = TimeSpan.Zero });
    }

    [Fact]
    public void The_team_to_change_is_those_who_are_on_it_now() => OneThread.Run(async () =>
    {
        var (service, run) = Open();
        _ = run.Follow();
        await Until(() => run.Loaded);
        var crew = run.CrewNow!;
        Assert.Equal(new One(One.Kind.Employee, "lin"), crew.Lead);
        // Clones are one seat, one who left is none, and one moved for want of quota is who they were.
        Assert.Equal([new(new(One.Kind.Employee, "lin")), new(new(One.Kind.Employee, "han"), 2), new(new(One.Kind.Agent, "claude"), 1, "写测试")], crew.Seats);
        Assert.True(await run.Bring(crew));
        var sent = service.Sent.Single(s => s.Path == "/api/runs/r1/actions").Body;
        Assert.Equal(("crew", 7, crew), (sent["type"].Str, sent["expectedSequence"].Int, Crew.Of(sent["team"])));
        run.Close();
    });

    [Fact]
    public void Each_call_goes_to_the_next_thing_that_waits_on_the_person() => OneThread.Run(async () =>
    {
        var (service, run) = Open();
        run.NextMention();
        Assert.Null(run.Lead.Jump);
        service.Says("/api/runs/r1/view", """
            {"seq":7,"live":true,"feed":{"mentions":[-3,-5]},"sessions":{"member:lead":{"rows":[{"kind":"post","id":-3,"post":{"kind":"ask","key":"a","you":true}},{"kind":"post","id":-5,"post":{"kind":"ask","key":"b","you":true}}]}}}
            """);
        _ = run.Follow();
        await Until(() => run.Loaded);
        run.Panel.Show(new PanelTab.Plan());
        run.Panel.Covers = true;
        var went = new List<int>();
        for (var i = 0; i < 3; i++)
        {
            run.NextMention();
            went.Add(run.Lead.Jump!.Value.Row);
        }
        Assert.Equal([-3, -5, -3], went);
        Assert.Null(run.Panel.Open);
        run.Close();
    });

    [Fact]
    public void A_delivery_and_its_changes_come_with_the_record() => OneThread.Run(async () =>
    {
        var (service, run) = Open();
        service.Says("/api/runs/r1/view", """
            {"seq":7,"live":true,"deliveries":[{"n":1,"d":{}},{"n":2,"d":{"headline":"好了"}}],"review":{"full":true},"cards":[{"kind":"decision","key":"q"},{"kind":"approval","key":"a"}],
             "page":{"changes":{"reports":[{"artifact":"p"}]},"inspector":{"diffs":[{"path":"all","kind":"run_changes"},{"path":"t1","kind":"subtask_changes","subtask":"T1"}],
               "delivered":[{"path":"a.md","name":"a.md"}],"written":[{"path":"b.md","name":"b.md"}],"files":[{"path":"c.txt","kind":"来自以后"}]}}}
            """);
        _ = run.Follow();
        await Until(() => run.Loaded);
        Assert.Equal((2, "好了", "q"), (run.Delivery.Delivery!.N, run.Delivery.Delivery.Headline, run.Delivery.Delivery.Decisions.Single().Key));
        run.ShowChanges(run.Reviews.Changes.Diffs[1]);
        Assert.Equal(("t1", new PanelTab.Changes()), (run.Reviews.Shown?.Path, run.Panel.Open));
        run.ShowChanges();
        Assert.Equal("all", run.Reviews.Shown?.Path);
        var made = Made.Of(run.View);
        Assert.Equal(["a.md", "b.md"], made.Documents.Select(d => d.Name));
        // A kind a later service knows is a file to open.
        Assert.Equal((1, false, false), (made.Pages.Count, made.Files.Single().IsDiff, made.None));
        Assert.True(Made.Of(RecordView.Empty).None);
        run.Close();
    });

    [Fact]
    public void What_was_used_is_read_only_while_the_plan_shows_it() => OneThread.Run(async () =>
    {
        var (service, run) = Open();
        _ = run.Follow();
        await Until(() => run.Loaded);
        Assert.Equal(0, service.Count("GET /api/runs/r1/usage"));
        Assert.Equal("", run.Used(0).Line);
        run.Panel.Show(new PanelTab.Plan());
        await Until(() => run.Usage is not null);
        Assert.Equal("1 token", run.Used(0).Line);
        run.Close();
    });

    private static async Task Until(Func<bool> done)
    {
        for (var i = 0; i < 500 && !done(); i++) await Task.Delay(10);
        Assert.True(done());
    }
}
