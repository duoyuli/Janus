using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The audit log of a task: what is read of it, when, and what the filters leave.</summary>
public sealed class AuditTests
{
    private const string Path = "/api/runs/r1";

    private static Json Event(int seq, string type = "member.message", string actor = "lead", string? to = null, string? subtask = null, string? target = null) =>
        Json.Of(("seq", seq), ("ts", 1000.0 * seq), ("type", type), ("actor", actor), ("to", to), ("subtask", subtask), ("text", $"第 {seq} 件"), ("data", Json.Of(("target", target))));

    /// <summary>A task at the last of <paramref name="log"/>, which it answers with from after the one asked for.</summary>
    private static FakeService Service(List<Json> log)
    {
        var service = new FakeService();
        service.Says("/api/meta", """{"atWork":[],"version":"0","auditCategories":{"member.message":"messages","subtask.critique":"critiques"}}""");
        service.Answers[Path] = asked =>
        {
            var query = asked.RequestUri!.Query;
            var after = query.Split('&', '?').FirstOrDefault(q => q.StartsWith("after=", StringComparison.Ordinal)) is { } q ? int.Parse(q[6..], System.Globalization.CultureInfo.InvariantCulture) : 0;
            var events = query.Contains("events=0", StringComparison.Ordinal) ? [] : log.Where(e => e["seq"].Int > after);
            return (HttpStatusCode.OK, Json.Of(("run", Json.Of(("snapshot", Json.Of(("members", Json.List([Json.Of(("id", "lead"), ("name", "林舟"))])))))), ("seq", log[^1]["seq"]), ("live", true), ("events", Json.List(events))).ToString());
        };
        service.Says(Path + "/view", Json.Of(("seq", log[^1]["seq"]), ("live", true), ("run", Json.Of(("kind", "goal"), ("status", "running"))),
            ("auditLine", Json.Of(("ok", false), ("text", "1 条规则不满足"), ("note", "共 2 条"))), ("audit", Json.List([Json.Of(("text", "先派活再开工"), ("ok", true)), Json.Of(("text", "每次交付都有结论"), ("ok", false), ("note", "第 2 次没有"))]))).ToString());
        return service;
    }

    private static async Task<RecordModel> Open(FakeService service)
    {
        var root = service.Store();
        // The categories come as the app starts.
        await root.Boot();
        await Until(() => service.Streams.Count == 1, "the app's own stream");
        var model = new RecordModel(root, "r1", Owner.Run) { Burst = TimeSpan.FromMilliseconds(5), Spacing = TimeSpan.FromMilliseconds(5), Backoff = TimeSpan.FromMilliseconds(20) };
        _ = model.Follow();
        await Until(() => model.Loaded && service.Streams.Count == 2, "the task");
        return model;
    }

    private static IEnumerable<int> Seqs(AuditLog log) => log.Rows.Select(e => e.Seq);

    [Fact]
    public void It_is_read_when_it_is_opened_and_kept_up_with() => Run(async () =>
    {
        List<Json> log = [Event(1, "run.created"), Event(2)];
        var service = Service(log);
        var model = await Open(service);
        Assert.False(model.Audit.Loaded);
        Assert.Equal(1, service.Count($"GET {Path}"));
        // An event before it is read is not half a log.
        log.Add(Event(3));
        await service.Streams[1].Write($"data: {log[2]}\n\n");
        await Until(() => model.Last == 3, "the third event");
        Assert.Empty(model.Audit.Events);

        await model.Audit.Load();
        Assert.Equal([1, 2, 3], Seqs(model.Audit));
        log.Add(Event(4));
        await service.Streams[1].Write($"data: {log[3]}\n\n");
        await Until(() => model.Audit.Events.Count == 4, "the next event");
        // Two were missed: what is not here is read, and nothing twice.
        log.AddRange([Event(5), Event(6)]);
        await service.Streams[1].Write($"data: {log[5]}\n\n");
        await Until(() => model.Audit.Events.Count == 6, "those that were missed");
        Assert.Equal([1, 2, 3, 4, 5, 6], Seqs(model.Audit));
        model.Close();
        model.Root.Close();
    });

    [Fact]
    public void One_that_cannot_be_read_says_so_and_can_be_read_again() => Run(async () =>
    {
        var service = Service([Event(1), Event(2)]);
        var model = await Open(service);
        var answers = service.Answers[Path];
        service.Says(Path, """{"message":"磁盘读不了"}""", HttpStatusCode.InternalServerError);
        await model.Audit.Load();
        Assert.Equal((false, "读取事件失败"), (model.Audit.Loaded, model.Audit.Failure?.Context));
        service.Answers[Path] = answers;
        await model.Audit.Load();
        Assert.Equal((true, null), (model.Audit.Loaded, model.Audit.Failure));
        model.Close();
        model.Root.Close();
    });

    [Fact]
    public void The_filters_leave_what_they_name() => Run(async () =>
    {
        var model = await Open(Service([Event(1, "run.created", "user"), Event(2, to: "han", subtask: "T1"), Event(3, "subtask.critique", "su", subtask: "T2", target: "T1"), Event(4, "something.new", "han", subtask: "T1")]));
        var audit = model.Audit;
        await audit.Load();
        audit.Category = "messages";
        Assert.Equal([2], Seqs(audit));
        // One the server does not place is among the subtasks'.
        audit.Category = "subtasks";
        Assert.Equal([1, 4], Seqs(audit));
        (audit.Category, audit.Subtask) = (AuditLog.Everything, "T1");
        Assert.Equal([2, 3, 4], Seqs(audit));
        audit.Actor = "han";
        Assert.Equal([2, 4], Seqs(audit));
        Assert.Equal(["user", "lead", "han", "su"], audit.Actors);

        // Asked for from elsewhere, the filters do not hide it.
        model.ShowAudit(at: 1);
        Assert.Equal([1, 2, 3, 4], Seqs(audit));
        Assert.Equal((1, new PanelTab.Audit()), (audit.Selected, model.Panel.Open));
        model.ShowAudit(subtask: "T2");
        Assert.Equal([3], Seqs(audit));
        Assert.Null(audit.Selected);
        model.Close();
        model.Root.Close();
    });

    [Fact]
    public void The_newest_are_listed_and_the_open_one_wherever_it_is() => Run(async () =>
    {
        var model = await Open(Service([.. Enumerable.Range(1, 1000).Select(i => Event(i))]));
        var audit = model.Audit;
        await audit.Load();
        Assert.Equal(700, audit.Start(audit.Rows));
        audit.Earlier();
        Assert.Equal(400, audit.Start(audit.Rows));
        audit.Selected = 10;
        Assert.Equal(9, audit.Start(audit.Rows));
        audit.Selected = 990;
        Assert.Equal(400, audit.Start(audit.Rows));
        model.Close();
        model.Root.Close();
    });

    [Fact]
    public void The_rules_are_the_servers() => Run(async () =>
    {
        var model = await Open(Service([Event(1)]));
        Assert.Equal((false, "1 条规则不满足", "共 2 条"), (model.Audit.Rules.Ok, model.Audit.Rules.Text, model.Audit.Rules.Note));
        Assert.Equal([("先派活再开工", true, ""), ("每次交付都有结论", false, "第 2 次没有")], model.Audit.Rules.All.Select(r => (r.Text, r.Ok, r.Note)));
        model.Close();
        model.Root.Close();
    });
}
