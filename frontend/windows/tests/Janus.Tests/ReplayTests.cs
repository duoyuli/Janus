using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The page as it was at an earlier event.</summary>
public sealed class ReplayTests
{
    private const string Path = "/api/runs/r1";

    private static string? Until(HttpRequestMessage asked) => asked.RequestUri!.Query.Split('?', '&').FirstOrDefault(q => q.StartsWith("until=", StringComparison.Ordinal))?[6..];

    /// <summary>A live task at event <paramref name="last"/>, whose title says which moment was asked for; `asked` has each of those.</summary>
    private static FakeService Service(int last, List<string?> asked)
    {
        var service = new FakeService();
        service.Says(Path, Json.Of(("run", Json.Of(("snapshot", Json.Of(("members", Json.List([Json.Of(("id", "lead"), ("name", "林舟"), ("lead", true))])))))), ("seq", last), ("live", true)).ToString());
        service.Answers[Path + "/view"] = request =>
        {
            var until = Until(request);
            asked.Add(until);
            var seq = until is null ? last : int.Parse(until, System.Globalization.CultureInfo.InvariantCulture);
            return (HttpStatusCode.OK, Json.Of(("seq", seq), ("live", until is null), ("title", until is null ? "现在" : $"第 {until} 条时"), ("run", Json.Of(("kind", "goal"), ("status", "running"))),
                ("actions", Json.Of(("pause", Json.Of(("ok", until is null))))), ("auditLine", Json.Of(("ok", true), ("text", until is null ? "都满足" : "那时")))).ToString());
        };
        service.Says(Path + "/actions", "{}");
        return service;
    }

    private static async Task<RecordModel> Open(FakeService service)
    {
        var model = new RecordModel(service.Store(), "r1", Owner.Run) { Burst = TimeSpan.FromMilliseconds(5), Spacing = TimeSpan.FromMilliseconds(5), Backoff = TimeSpan.FromMilliseconds(20) };
        _ = model.Follow();
        await OneThread.Until(() => model.Loaded && service.Streams.Count == 1, "the task");
        return model;
    }

    [Fact]
    public void It_shows_that_moment_and_then_now_again() => Run(async () =>
    {
        var model = await Open(Service(9, []));
        model.GoTo(3);
        Assert.Equal((3, false), (model.Replay, model.Live));
        await OneThread.Until(() => model.View.Title == "第 3 条时", "the third event");
        Assert.False(model.MayTurn);
        // The log is checked as it is now, whatever the page shows.
        Assert.Equal("都满足", model.Audit.Rules.Text);
        // Further on and back, each as it was; never beyond the ends.
        model.GoTo(100);
        await OneThread.Until(() => model.View.Title == "第 9 条时", "the last event");
        model.GoTo(0);
        await OneThread.Until(() => model.View.Title == "第 1 条时", "the first event");
        model.GoTo(null);
        await OneThread.Until(() => model.View.Title == "现在", "the present");
        Assert.Equal((null, true, true), (model.Replay, model.Live, model.MayTurn));
        model.Close();
    });

    [Fact]
    public void Nothing_is_done_in_the_past() => Run(async () =>
    {
        var service = Service(9, []);
        var model = await Open(service);
        model.GoTo(3);
        // Before that moment is on the page as well.
        Assert.False(await model.TurnPause());
        Assert.False(await model.Act(Json.Of(("type", "cancel"))));
        Assert.Empty(service.Sent);
        Assert.Null(model.CrewNow);
        model.GoTo(null);
        await OneThread.Until(() => model.Live, "the present");
        Assert.True(await model.TurnPause());
        Assert.Single(service.Sent);
        model.Close();
    });

    [Fact]
    public void Many_steps_at_once_end_at_the_last_and_news_does_not_move_it() => Run(async () =>
    {
        var asked = new List<string?>();
        var service = Service(500, asked);
        var model = await Open(service);
        asked.Clear();
        for (var at = 1; at <= 300; at++) model.GoTo(at);
        await OneThread.Until(() => model.View.Title == "第 300 条时", "where the slider stopped");
        Assert.InRange(asked.Count, 1, 3);
        asked.Clear();
        await service.Streams[0].Write("""data: {"seq":501,"type":"member.message"}""" + "\n\n");
        await OneThread.Until(() => model.Last == 501, "the next event");
        await Task.Delay(50);
        Assert.Empty(asked);
        Assert.Equal((300, false), (model.Replay, model.Live));
        model.Close();
    });

    /// <summary>What an agent writes now is not of then, and is there again after.</summary>
    [Fact]
    public void What_is_being_written_waits_for_the_present() => Run(async () =>
    {
        var service = Service(9, []);
        var model = await Open(service);
        Task Write(string text) => service.Streams[0].Say("live", Json.Of(("seq", 9), ("previews", Json.Of(("member:lead", Json.Of(("text", text)))))).ToString());
        await Write("正在写");
        await OneThread.Until(() => model.Lead.Preview?.Text == "正在写", "the preview");
        model.GoTo(3);
        await OneThread.Until(() => model.View.Seq == 3, "the third event");
        Assert.Null(model.Lead.Preview);
        model.GoTo(null);
        await OneThread.Until(() => model.Lead.Preview?.Text == "正在写", "the preview again");
        model.GoTo(3);
        await OneThread.Until(() => model.View.Seq == 3, "the third event");
        await Write("写了更多");
        await Task.Delay(50);
        Assert.Null(model.Lead.Preview);
        model.GoTo(null);
        await OneThread.Until(() => model.Lead.Preview?.Text == "写了更多", "the newer preview");
        model.Close();
    });
}
