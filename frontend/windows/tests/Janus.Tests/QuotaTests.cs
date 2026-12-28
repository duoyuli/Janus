using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>How those an Agent out of quota stopped go on: what each choice changes, and that it is changed once.</summary>
public sealed class QuotaTests
{
    private const string Path = "/api/solos/s1";

    private static string View(int seq, string? suggested = "b", params string[] choices) => Json.Of(("seq", seq), ("live", false), ("run", Json.Of(("kind", "chat"), ("status", "failed"))),
        ("board", Json.Of(("pending", Json.List([Json.Of(("kind", "question")), .. suggested is null ? Array.Empty<Json>() : [Json.Of(("kind", "quota"), ("decision", "q1"), ("title", "甲的额度用完了"), ("members", Json.List(["lead"])),
            ("quota", Json.Of(("agent", Json.Of(("id", "a"), ("name", "甲"))), ("goOn", "还用 甲 接着做"), ("suggested", suggested),
                ("choices", Json.List(choices.Select(c => Json.Of(("agent", c), ("name", c), ("line", $"{c} 的模型"), ("goOn", $"换成 {c} 接着做"))))))))]]))))).ToString();

    private static async Task<(FakeService, RecordModel, QuotaAnswer)> Opened(string suggested = "b", params string[] choices)
    {
        var service = new FakeService();
        service.Says(Path, """{"run":{"snapshot":{"members":[{"id":"lead","name":"小周"}]}},"seq":2,"live":false}""");
        service.Says(Path + "/view", View(2, suggested, choices));
        service.Says(Path + "/actions", "{}");
        var model = new RecordModel(service.Store(), "s1", Owner.Solo) { Burst = TimeSpan.FromMilliseconds(5), Spacing = TimeSpan.FromMilliseconds(5) };
        _ = model.Follow();
        await Until(() => model.Loaded && service.Streams.Count == 1, "the chat");
        return (service, model, Assert.Single(model.OutOfQuota));
    }

    private static List<Json> Sent(FakeService service) => [.. service.Sent.Where(s => s.Path == Path + "/actions").Select(s => s.Body)];

    private static async Task Moves(FakeService service, RecordModel model, int seq, string? suggested, params string[] choices)
    {
        service.Says(Path + "/view", View(seq, suggested, choices));
        // An answer opens the record again, on a stream of its own.
        await Until(() => service.Streams.Count == 1 + Sent(service).Count, "the stream");
        await service.Streams[^1].Write($$"""data: {"seq":{{seq}},"type":"quota.ran_out"}""" + "\n\n");
        await Until(() => model.View.Seq == seq, "the newer view");
    }

    [Fact]
    public void They_go_on_on_the_agent_suggested_or_on_another_picked() => Run(async () =>
    {
        var (service, model, answer) = await Opened("b", "b", "c");
        Assert.True(answer.Swapping);
        Assert.Equal(("换成 b 接着做", "b 的模型"), (answer.GoOn, answer.Other!.Line));
        answer.Swap("c");
        Assert.Equal("换成 c 接着做", answer.GoOn);
        await answer.Send();
        var body = Assert.Single(Sent(service));
        Assert.Equal(("quota", "q1", "c"), (body["type"].Str, body["key"].Str, body["to"].Str));
        Assert.True(body["always"].IsNull);
        model.Close();
    });

    [Fact]
    public void Always_goes_with_a_swap_alone() => Run(async () =>
    {
        var (service, model, answer) = await Opened("b", "b");
        answer.Always = true;
        answer.Stay();
        Assert.Equal((false, "还用 甲 接着做"), (answer.Swapping, answer.GoOn));
        await answer.Send();
        var stayed = Assert.Single(Sent(service));
        Assert.True(stayed["to"].IsNull && stayed["always"].IsNull);
        await Moves(service, model, 3, "b", "b");
        answer.Swap("b");
        await answer.Send();
        Assert.True(Sent(service)[1]["always"].Truthy);
        model.Close();
    });

    [Fact]
    public void With_no_agent_to_go_to_they_stay() => Run(async () =>
    {
        var (service, model, answer) = await Opened("");
        Assert.Equal((false, "还用 甲 接着做"), (answer.Swapping, answer.GoOn));
        await answer.Send();
        Assert.True(Assert.Single(Sent(service))["to"].IsNull);
        model.Close();
    });

    /// <summary>What the person picked stays as the record goes on, until the Agent suggested ran out too: then going on on what was picked could be refused.</summary>
    [Fact]
    public void What_is_picked_stays_until_the_suggestion_moves() => Run(async () =>
    {
        var (service, model, answer) = await Opened("b", "b", "c");
        answer.Stay();
        await Moves(service, model, 3, "b", "b", "c");
        Assert.Same(answer, Assert.Single(model.OutOfQuota));
        Assert.False(answer.Swapping);
        await Moves(service, model, 4, "c", "c");
        Assert.Equal((true, "c"), (answer.Swapping, answer.Other!.Agent));
        await Moves(service, model, 5, "");
        Assert.False(answer.Swapping);
        await Moves(service, model, 6, null);
        Assert.Empty(model.OutOfQuota);
        model.Close();
    });

    [Fact]
    public void An_answer_goes_once_and_again_only_when_it_did_not_arrive() => Run(async () =>
    {
        var (service, model, answer) = await Opened("b", "b");
        await Task.WhenAll(answer.Send(), answer.Send());
        await answer.Send();
        Assert.Single(Sent(service));
        Assert.True(answer.Sending);
        // It waits again, for the one it went to.
        await Moves(service, model, 3, "b", "b");
        Assert.False(answer.Sending);

        service.Says(Path + "/actions", """{"message":"它的额度也用完了"}""", HttpStatusCode.BadRequest);
        await answer.Send();
        Assert.False(answer.Sending);
        Assert.Equal(2, Sent(service).Count);
        model.Close();
    });

    [Fact]
    public void A_view_says_why_it_stopped_and_how_it_goes_on()
    {
        var view = new RecordView(Json.Parse("""{"resumeNote":"可以从失败处继续。","pauseNote":{"title":"Janus 暂停了任务","fix":"连上网络后继续"},"tokenNote":"用了 12 万 token"}"""));
        Assert.Equal(("可以从失败处继续。", "Janus 暂停了任务", "用了 12 万 token"), (view.ResumeNote, view.PauseNote?.Title, view.TokenNote));
        Assert.Equal((null, null, null, 0), (RecordView.Empty.ResumeNote, RecordView.Empty.PauseNote, RecordView.Empty.TokenNote, RecordView.Empty.Quota.Count));
    }
}
