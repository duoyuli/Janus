using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class LoopTests
{
    private const string Two = """
        {"loops":[{"id":"l1","project":"site","solo":"s1","title":"看报错","state":"active"},
                  {"id":"l2","project":"site","solo":"s2","title":"看 CI","state":"paused","canWake":true}]}
        """;

    private static Loop Read(string json) => new(Json.Parse(json));

    [Theory]
    [InlineData("""{"kind":"minutes","minutes":30}""", "*/30 * * * *")]
    [InlineData("""{"kind":"hours","hours":1}""", "0 * * * *")]
    [InlineData("""{"kind":"hours","hours":6}""", "0 */6 * * *")]
    [InlineData("""{"kind":"daily","hour":9,"minute":5}""", "5 9 * * *")]
    [InlineData("""{"kind":"weekdays","hour":18,"minute":0}""", "0 18 * * 1-5")]
    [InlineData("""{"kind":"weekly","day":0,"hour":8,"minute":30}""", "30 8 * * 0")]
    [InlineData("""{"kind":"monthly","day":15,"hour":7,"minute":0}""", "0 7 15 * *")]
    [InlineData("""{"kind":"cron","cron":"*/7 * * * *"}""", "*/7 * * * *")]
    public void The_form_says_the_schedule_the_server_read(string shape, string cron)
    {
        var draft = LoopDraft.Of(Read($$"""{"id":"l1","schedule":{"cron":"{{cron}}"},"scheduleShape":{{shape}}}"""));
        Assert.Equal(cron, draft.When.Schedule);
        Assert.Equal(cron, draft.Body["schedule"]["cron"].Str);
    }

    [Fact]
    public void One_that_looks_only_when_called_has_no_schedule()
    {
        var draft = LoopDraft.Of(Read("""{"id":"l1","schedule":null,"prompt":"看看"}"""));
        Assert.Equal((ScheduleDraft.Often.Called, true), (draft.When.When, draft.Body["schedule"].IsNull));
        // Writing the expression starts from what the form said.
        Assert.Equal("0 9 * * *", draft.When.In(ScheduleDraft.Often.Daily).In(ScheduleDraft.Often.Cron).Cron);
    }

    [Fact]
    public void A_new_one_needs_only_what_to_look_at()
    {
        Assert.Equal("先写看什么", new LoopDraft().Missing);
        var draft = new LoopDraft { Name = "报错", Prompt = "看报错" };
        Assert.Null(draft.Missing);
        Assert.Equal(["name", "prompt", "schedule"], draft.Body.Object.Keys.Order(StringComparer.Ordinal));
    }

    [Fact]
    public void The_day_moves_under_what_the_server_said()
    {
        const double hour = 3_600_000, now = 1000 * hour;
        var day = new LoopDay(Json.Of(
            ("past", Json.List(new[] { -13, -6 }.Select(h => Json.Of(("at", now + h * hour), ("state", "dispatched"))))),
            ("ahead", Json.List(new Json[] { now + 6 * hour, now + 13 * hour })), ("marks", Json.List([Json.Of(("at", now), ("text", "12:00")), Json.Of(("at", now - 11.9 * hour), ("text", "0:00"))]))));
        Assert.Equal([new(0.75, null), new(0.25, WakeState.Dispatched)], LoopLane.Marks(day, now));
        Assert.Equal([(0.5, "12:00")], LoopLane.Hours(day, now));
        // Its time went by: a wake by now, which the next read has. The next came into the day.
        Assert.Equal([(double?)0.7917], LoopLane.Marks(day, now + 6 * hour).Select(m => (double?)Math.Round(m.At, 4)));
    }

    [Fact]
    public void A_wake_that_handed_something_out_is_drawn_over_the_next_that_found_nothing()
    {
        const double minute = 60 * 1000, now = 1_767_000_000_000;
        var states = new[] { "dispatched", "quiet", "failed", "awake", "quiet" };
        var day = new LoopDay(Json.Of(("past", Json.List(states.Select((s, i) => Json.Of(("at", now - (10 - i) * minute), ("state", s))))), ("ahead", Json.List(new Json[] { now + minute })), ("marks", Json.List([]))));
        Assert.Equal([null, WakeState.Quiet, WakeState.Quiet, WakeState.Awake, WakeState.Failed, WakeState.Dispatched], LoopLane.Marks(day, now).Select(m => m.State));
    }

    [Fact]
    public void The_log_shown_is_that_of_the_loop_on_the_page() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/loops", Two);
        service.Says("/api/loops/l1/log", """[{"time":"今天 09:00，没看成","state":"failed","summary":"找不到 Agent"},{"time":"昨天 09:00","state":"dispatched","summary":"到点了","dispatched":[{"id":"r1","owner":"run","title":"修报错"}]}]""");
        service.Says("/api/loops/l2/log", """[{"time":"今天 10:00","state":"awake","summary":"正在看…"}]""");
        var root = service.Store();
        var loops = new LoopsStore(root);
        await loops.Load();
        Assert.Equal(("l1", null), (loops.Shown("site")!.Id, loops.Stopped));
        await loops.Follow("l1");
        Assert.Equal(["今天 09:00，没看成 找不到 Agent", "昨天 09:00 到点了"], loops.Log!.Wakes.Select(w => $"{w.Time} {w.Said}"));
        Assert.Equal(new LoopWake.Out("r1", Owner.Run, "修报错"), loops.Log.Wakes[1].Dispatched.Single());
        // Another is picked while the first is read again: what comes late is not shown.
        var late = loops.Follow("l1");
        loops.Open(loops.All[1]);
        await Task.WhenAll(late, loops.Follow("l2"));
        Assert.Equal(("l2", "正在看…", "看 CI"), (loops.Log!.Loop, loops.Log.Wakes.Single().Said, loops.Shown("site")!.Title));
        Assert.Equal(new Screen.Loops("site"), root.Screen);
        var before = service.Count("GET /api/loops/l2/log");
        await loops.Heard([new StreamNotice.Thing(StreamNotice.Things.Loop)]);
        Assert.Equal(before + 1, service.Count("GET /api/loops/l2/log"));
        loops.CloseLog();
        await loops.Heard([new StreamNotice.Thing(StreamNotice.Things.Loop)]);
        Assert.Equal((before + 1, null), (service.Count("GET /api/loops/l2/log"), loops.Log));
    });

    [Fact]
    public void Without_the_project_hub_none_works_and_that_is_said_until_they_can() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/loops", Two.TrimEnd()[..^1] + ""","stopped":{"title":"值班都停了","fix":"项目主控的 Agent 停用了","actions":[{"label":"去设置","to":{"kind":"open","place":"agents"}}]}}""");
        var loops = new LoopsStore(service.Store());
        await loops.Load();
        Assert.Equal((2, "值班都停了", "去设置"), (loops.All.Count, loops.Stopped!.Title, loops.Stopped.Actions.Single().Label));
        var stopped = service.Count("GET /api/loops");
        await loops.Heard([new StreamNotice.Thing(StreamNotice.Things.Library)]);
        Assert.Equal(stopped, service.Count("GET /api/loops"));
        // 项目主控 is on another Agent, and then that Agent is of use no more: both are heard of as what they are, not as a Loop.
        service.Says("/api/loops", Two);
        await loops.Heard([new StreamNotice.Thing(StreamNotice.Things.Employees)]);
        Assert.Null(loops.Stopped);
        service.Says("/api/loops", Two.TrimEnd()[..^1] + ""","stopped":{"title":"值班都停了"}}""");
        await loops.Heard([new StreamNotice.Agent("claude")]);
        Assert.Equal("值班都停了", loops.Stopped!.Title);
    });

    [Theory]
    [InlineData("loop", true)]
    [InlineData("chat", false)]
    public void A_loops_session_on_screen_is_read_again_when_the_project_hub_may_have_changed(string kind, bool again) => Run(async () =>
    {
        const string Session = "/api/solos/s1";
        var service = new FakeService();
        void Says(string state) => service.Says(Session + "/view", $$"""{ "run": { "kind": "{{kind}}" }, "seq": 1, "live": true, "sessions": { "member:lead": { "mode": { "state": "{{state}}" } } } }""");
        service.Says(Session, $$"""{"run":{"kind":"{{kind}}"},"seq":1,"live":true}""");
        service.Says(Session + "/actions", "{}");
        Says("摸鱼中");
        var root = service.Store();
        root.Open(new Screen.Record("s1", Owner.Solo));
        var records = new RecordStore(root);
        var shown = records.Shown!;
        await Until(() => shown.Loaded, "the session");
        await Task.Delay(100);
        // No event of the session comes with either.
        foreach (var (notice, state) in new (StreamNotice, string)[] { (new StreamNotice.Thing(StreamNotice.Things.Employees), "值班停了"), (new StreamNotice.Agent("claude"), "接着来") })
        {
            var read = service.Count($"GET {Session}/view");
            Says(state);
            await ((IStreamListener)records).Heard([notice]);
            if (again) await Until(() => shown.Lead.Session.Mode.State == state, state);
            else await Task.Delay(500);
            Assert.Equal(again, service.Count($"GET {Session}/view") > read);
        }
        root.Close();
        records.Close();
    });

    [Fact]
    public void It_is_made_changed_paused_and_deleted_on_the_server() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/loops", Two);
        service.Says("/api/projects/site/loops", """{"id":"l2","project":"site"}""");
        service.Says("/api/loops/l1", "{}");
        service.Says("/api/loops/l1/pause", "{}");
        var root = service.Store();
        var loops = new LoopsStore(root);
        Assert.True(await loops.Save("site", null, Json.Of(("prompt", "看"))));
        Assert.Equal((new Screen.Loops("site"), "l2"), (root.Screen, loops.Picked));
        var loop = loops.All[0];
        Assert.True(await loops.Save("site", loop, Json.Of(("prompt", "看"))));
        await loops.Pause(loop);
        Assert.Contains("PUT /api/loops/l1", service.Asked);
        Assert.Contains("POST /api/loops/l1/pause", service.Asked);

        root.Open(new Screen.Record("s1", Owner.Solo));
        await loops.Delete(loop);
        Assert.Equal("删除值班「看报错」？", service.Effects.Asked!.Title);
        Assert.DoesNotContain("DELETE /api/loops/l1", service.Asked);
        service.Effects.Yes = true;
        await loops.Delete(loop);
        Assert.Contains("DELETE /api/loops/l1", service.Asked);
        Assert.Equal(new Screen.Loops("site"), root.Screen);

        service.Says("/api/projects/site/loops", """{"message":"要写看什么"}""", HttpStatusCode.BadRequest);
        Assert.False(await loops.Save("site", null, Json.Of(("prompt", "看"))));
        Assert.Equal(("要写看什么", "保存值班失败"), root.Problems.Select(p => (p.Problem.Title, p.Problem.Context)).Single());
    });

    [Fact]
    public void A_schedule_is_checked_by_the_server() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/loops/schedule", """{"upcoming":["接下来：今天 09:00 ·","明天 09:00"]}""");
        var root = service.Store();
        Assert.Equal((Many.Of(["接下来：今天 09:00 ·", "明天 09:00"]), null), await root.Upcoming("0 9 * * *"));
        service.Says("/api/loops/schedule", """{"message":"要写 5 段"}""", HttpStatusCode.BadRequest);
        Assert.Equal((Many.Of<string>([]), "要写 5 段"), await root.Upcoming("0 9"));
    });
}
