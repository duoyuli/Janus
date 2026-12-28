using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The steward's briefs: which one shows, writing and deleting one, when one is written each day.</summary>
public sealed class StewardBriefsTests
{
    private const string At = "/api/steward";

    private const string View = """
        {"name":"小管","talkable":true,"working":null,"sources":[{"id":"f","kind":"folder","name":"笔记","enabled":true}],
         "setup":{"step":null,"briefAt":"07:45","briefDefault":"08:30","briefLine":"每天 07:45",
           "briefTo":[{"field":"briefWechat","label":"微信","on":false,"enabled":true,"note":"经过微信"}]},
         "noBrief":"还没有简报","briefs":[{"id":"b2","day":"今天","weekday":"周一"},{"id":"b1","day":"昨天","weekday":"周日"}],
         "brief":{"id":"b2","title":"今天的简报","meta":"周一 07:45 · 收进了 笔记 1 条","sent":{"text":"发到微信了","ok":true},"text":"今日简报","result":"这份简报记了 1 条跟进","after":["跟进：记了 1 条"],
           "send":[{"id":"f1","text":"发报表","state":"open","sendable":true}],
           "review":[{"id":"g1","page":"人物/张三","line":"改写你写的一条","was":"旧","text":"新","why":"换了工作"}],
           "changes":[{"commit":"c1","page":"张三","line":"改了「张三」","who":"管家","at":"今天 07:44"}]},
         "messages":[{"id":"b2","kind":"brief","text":"写了今天的简报","parts":{"brief":"b2","open":"查看"}},{"id":"d","kind":"due","text":"到时间了","parts":null},{"id":"t","kind":"trouble","text":"Codex 没有登录","parts":null},{"id":"u","kind":"upgrade","text":"会话整个存下来","parts":null}],
         "activity":[{"day":"今天","rows":[{"id":"a1","line":"写了今天的简报","action":"brief","target":"b2"},{"id":"a0","line":"写了昨天的简报（已删除）","action":null,"target":null}]}]}
        """;

    private static async Task<(FakeService, StewardStore, List<string>)> Opened(string view = View)
    {
        var (service, queries) = (new FakeService(), new List<string>());
        service.Answers[At] = request =>
        {
            queries.Add(request.RequestUri!.Query.Contains("brief=b1", StringComparison.Ordinal) ? "b1" : request.RequestUri.Query.Contains("brief=", StringComparison.Ordinal) ? "?" : "latest");
            return (HttpStatusCode.OK, view);
        };
        var store = new StewardStore(service.Store());
        await store.Load();
        return (service, store, queries);
    }

    [Fact]
    public void The_view_says_what_the_brief_holds_and_where_it_is_named()
    {
        var view = new StewardView(Json.Parse(View));
        Assert.Equal(new BriefDay("b1", "昨天", "周日"), view.Briefs[1]);
        var b = view.Brief!;
        Assert.Equal(["周一 07:45 · 收进了 笔记 1 条", "发到微信了"], b.Facts);
        Assert.Equal(("发报表", "张三", "管家"), (b.Send.Single().Text, b.Review.Single().Title, b.Changes.Single().Who));
        Assert.Equal(("b2", "查看"), view.Messages[0].Brief);
        Assert.Null(view.Messages[1].Brief);
        Assert.Equal((StewardMessageKind.Trouble, "Codex 没有登录", true), (view.Messages[2].Kind, view.Messages[2].Text, view.Messages[2].Brief is null));
        Assert.Equal((StewardMessageKind.Upgrade, "会话整个存下来"), (view.Messages[3].Kind, view.Messages[3].Text));
        // One deleted since is only told of.
        Assert.Equal(["b2", null], view.Activity[0].Rows.Select(r => r.Brief));
        Assert.True(view.Setup.Brief is { On: true, Default: "08:30" } && view.Setup.Brief.To.Single() == new BriefTo("briefWechat", "微信", "经过微信", false, true));
        Assert.Null(new StewardView(Json.Parse("""{"brief":null,"noBrief":"还没有简报"}""")).Brief);
    }

    [Fact]
    public void The_one_picked_stays_through_news_until_another_is() => Run(async () =>
    {
        var (_, store, queries) = await Opened();
        await store.ShowBrief("b1");
        await store.ReadAll();
        await store.ShowBrief(null);
        Assert.Equal(["latest", "b1", "b1", "latest"], queries);
        Assert.Equal(StewardTab.Briefs, store.Tab);
    });

    [Fact]
    public void One_is_written_at_a_time_and_the_latest_shows() => Run(async () =>
    {
        var (service, store, queries) = await Opened();
        await store.ShowBrief("b1");
        service.Says(At + "/brief", """{"id":"b3"}""");
        var writing = store.WriteBrief();
        Assert.True(store.Briefing && !store.CanBrief);
        await store.WriteBrief();
        await writing;
        Assert.Equal((1, false, null), (service.Count("POST /api/steward/brief"), store.Briefing, store.Brief));
        Assert.Equal("latest", queries[^1]);
        service.Says(At + "/brief", """{"message":"模型没回"}""", HttpStatusCode.BadGateway);
        await store.WriteBrief();
        Assert.Equal(("简报没写成", false), (store.Root.Problems[^1].Problem.Context, store.Briefing));
    });

    [Theory]
    [InlineData("""{"sources":[],"working":null}""")]
    [InlineData("""{"sources":[{"id":"f","kind":"folder"}],"working":"正在想…"}""")]
    public void None_is_asked_for_with_nothing_to_read_or_while_it_works(string view) => Run(async () =>
    {
        var (service, store, _) = await Opened(view);
        await store.WriteBrief();
        Assert.False(store.CanBrief);
        Assert.Equal(0, service.Count("POST /api/steward/brief"));
    });

    [Fact]
    public void Deleting_one_asks_first_and_goes_on_with_the_latest() => Run(async () =>
    {
        var (service, store, _) = await Opened();
        await store.ShowBrief("b2");
        await store.DropBrief(store.View!.Brief!);
        Assert.Equal(("b2", 0), (store.Brief, service.Count("DELETE /api/steward/briefs/b2")));
        service.Effects.Yes = true;
        service.Says(At + "/briefs/b2", "{}");
        await store.DropBrief(store.View!.Brief!);
        Assert.Equal((null, 1), (store.Brief, service.Count("DELETE /api/steward/briefs/b2")));
    });

    [Fact]
    public void When_it_is_written_is_saved_with_where_else_it_goes() => Run(async () =>
    {
        var (service, store, _) = await Opened();
        service.Says(At + "/settings", "{}");
        Assert.True(await store.BriefAt(9, 5, new Dictionary<string, bool> { ["briefWechat"] = true }));
        Assert.Equal(Json.Parse("""{"briefAt":"09:05","briefWechat":true}"""), service.Sent[^1].Body);
        await store.BriefDaily(false);
        Assert.Equal(Json.Parse("""{"briefAt":""}"""), service.Sent[^1].Body);
        await store.BriefDaily(true);
        Assert.Equal(Json.Parse("""{"briefAt":"08:30"}"""), service.Sent[^1].Body);
        service.Says(At + "/settings", """{"message":"先连上微信"}""", HttpStatusCode.BadRequest);
        Assert.False(await store.BriefAt(9, 5, new Dictionary<string, bool> { ["briefWechat"] = true }));
    });

    [Fact]
    public void A_suggestion_is_taken_or_let_go() => Run(async () =>
    {
        var (service, store, _) = await Opened();
        service.Says(At + "/suggestions/g1/adopt", "{}");
        service.Says(At + "/suggestions/g1/dismiss", "{}");
        await store.Answered(store.View!.Brief!.Review[0], adopt: true);
        await store.Answered(store.View!.Brief!.Review[0], adopt: false);
        Assert.Equal((1, 1), (service.Count("POST /api/steward/suggestions/g1/adopt"), service.Count("POST /api/steward/suggestions/g1/dismiss")));
    });
}
