using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class LoopTests
{
    private const string Two = """
        {"loops":[{"id":"l1","project":"site","solo":"s1","title":"看报错","by":{"employee":"zhou"},"byPerson":{"name":"小周"},"to":{"employee":"zhou"},"toText":"小周自己","state":"active"},
                  {"id":"l2","project":"site","solo":"s2","title":"看 CI","by":{"employee":"zhou"},"to":{"preset":"p"},"toText":"交给 发布小队","state":"paused","canWake":true}]}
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
        var draft = LoopDraft.Of(Read($$"""{"id":"l1","schedule":{"cron":"{{cron}}"},"scheduleShape":{{shape}}}"""), null);
        Assert.Equal(cron, draft.When.Schedule);
        Assert.Equal(cron, draft.Body["schedule"]["cron"].Str);
    }

    [Fact]
    public void One_that_looks_only_when_called_has_no_schedule()
    {
        var draft = LoopDraft.Of(Read("""{"id":"l1","schedule":null,"prompt":"看看"}"""), null);
        Assert.Equal((ScheduleDraft.Often.Called, true), (draft.When.When, draft.Body["schedule"].IsNull));
        // Writing the expression starts from what the form said.
        Assert.Equal("0 9 * * *", draft.When.In(ScheduleDraft.Often.Daily).In(ScheduleDraft.Often.Cron).Cron);
    }

    [Fact]
    public void Who_gets_what_it_finds_is_nobody_the_watcher_or_someone_picked()
    {
        var codex = new One(One.Kind.Agent, "codex");
        var site = new Project(Json.Parse("""{"id":"site","who":{"agent":"codex"}}"""));
        var fresh = LoopDraft.New(site);
        Assert.Equal((codex, LoopDraft.Finds.Own, "先写看什么"), (fresh.By, fresh.To, fresh.Missing));
        Assert.Equal("codex", fresh.Body["to"]["agent"].Str);
        Assert.True((fresh with { To = LoopDraft.Finds.Told }).Body["to"].IsNull);
        Assert.Equal((null, LoopDraft.Finds.Told), (LoopDraft.New(null).By, LoopDraft.New(null).To));
        // A team gets it.
        var team = fresh with { Prompt = "看", To = LoopDraft.Finds.Other, Other = new Who.Preset("p") };
        Assert.Equal((codex, LoopDraft.Finds.Other, null), (team.By, team.To, team.Missing));
        Assert.Equal("p", team.Body["to"]["preset"].Str);
        Assert.Equal("先选交给谁", (team with { Other = null }).Missing);
        Assert.Equal("先选谁来值班", (team with { By = null }).Missing);
    }

    [Fact]
    public void The_day_moves_under_what_the_server_said()
    {
        const double hour = 3_600_000, now = 1000 * hour;
        var day = new LoopDay(Json.Of(
            ("past", Json.List(new[] { -13, -6 }.Select(h => Json.Of(("at", now + h * hour), ("state", "dispatched"))))),
            ("ahead", Json.List(new Json[] { now + 6 * hour, now + 13 * hour })), ("marks", Json.List([Json.Of(("at", now), ("text", "12:00")), Json.Of(("at", now - 11.9 * hour), ("text", "0:00"))]))));
        Assert.Equal([new(0.25, WakeState.Dispatched), new(0.75, null)], LoopLane.Marks(day, now));
        Assert.Equal([(0.5, "12:00")], LoopLane.Hours(day, now));
        // Its time went by: a wake by now, which the next read has. The next came into the day.
        Assert.Equal([(double?)0.7917], LoopLane.Marks(day, now + 6 * hour).Select(m => (double?)Math.Round(m.At, 4)));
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
        Assert.Equal(("l1", "zhou", "小周自己"), (loops.Shown("site")!.Id, loops.Shown("site")!.Person.Id, loops.Shown("site")!.Gives));
        await loops.Follow("l1");
        Assert.Equal(["今天 09:00，没看成 找不到 Agent", "昨天 09:00 到点了"], loops.Log!.Wakes.Select(w => $"{w.Time} {w.Said}"));
        Assert.Equal(new LoopWake.Out("r1", Owner.Run, "修报错"), loops.Log.Wakes[1].Dispatched.Single());
        // Another is picked while the first is read again: what comes late is not shown.
        var late = loops.Follow("l1");
        loops.Open(loops.All[1]);
        await Task.WhenAll(late, loops.Follow("l2"));
        Assert.Equal(("l2", "正在看…", "交给 发布小队"), (loops.Log!.Loop, loops.Log.Wakes.Single().Said, loops.Shown("site")!.Gives));
        Assert.Equal(new Screen.Loops("site"), root.Screen);
        var before = service.Count("GET /api/loops/l2/log");
        await loops.Heard(new StreamNotice.Thing(StreamNotice.Things.Loop));
        Assert.Equal(before + 1, service.Count("GET /api/loops/l2/log"));
        loops.CloseLog();
        await loops.Heard(new StreamNotice.Thing(StreamNotice.Things.Loop));
        Assert.Equal((before + 1, null), (service.Count("GET /api/loops/l2/log"), loops.Log));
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

        service.Says("/api/projects/site/loops", """{"message":"团队不能值班"}""", HttpStatusCode.BadRequest);
        Assert.False(await loops.Save("site", null, Json.Of(("prompt", "看"))));
        Assert.Equal(("团队不能值班", "保存值班失败"), root.Problems.Select(p => (p.Problem.Title, p.Problem.Context)).Single());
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
