using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The steward's briefs: which one shows, that it was looked at, writing and deleting one, when the daily one is written.</summary>
public sealed class StewardBriefsTests
{
    private const string At = "/api/steward";

    private const string View = """
        {"name":"小管","talkable":true,"working":null,"sources":[{"id":"f","kind":"folder","name":"笔记","enabled":true}],
         "briefRows":[{"kind":"daily","n":null,"name":"每日简报","when":"每天 07:45","line":"每天 07:45","on":true,"fresh":true,"failed":false,"canWrite":true,"note":null}],
         "setup":{"step":null,"briefOn":true,"briefAt":"07:45",
           "briefTo":[{"field":"briefWechat","label":"微信","on":false,"enabled":true,"note":"经过微信"}]},
         "noBrief":"还没有简报","briefs":[{"id":"b2","day":"今天","weekday":"周一"},{"id":"b1","day":"昨天","weekday":"周日"}],
         "brief":{"id":"b2","title":"今天的简报","meta":"周一 07:45 · 收进 1 条新内容，已发到微信","metaDetail":"收进了 笔记 1 条","text":"今日简报","result":"这份简报记了 1 条跟进","after":["跟进：记了 1 条"],
           "send":[{"id":"f1","text":"发报表","state":"open","sendable":true}],
           "review":[{"id":"g1","page":"人物/张三","line":"改写你写的一条","was":"旧","text":"新","why":"换了工作"}],
           "changes":[{"commit":"c1","page":"张三","line":"改了「张三」","who":"管家","at":"今天 07:44"}],"changesLine":"Wiki 改了 1 处"},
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
        Assert.Equal(new BriefRow(BriefKind.Daily, null, "每日简报", "每天 07:45", "每天 07:45", true, true, false, true, null), view.BriefRows.Single());
        Assert.Equal(("周一 07:45 · 收进 1 条新内容，已发到微信", "收进了 笔记 1 条", "Wiki 改了 1 处"), (b.Meta, b.Detail, b.Changed));
        Assert.Equal(("发报表", "张三", "管家"), (b.Send.Single().Text, b.Review.Single().Title, b.Changes.Single().Who));
        Assert.Equal(("b2", "查看"), view.Messages[0].Brief);
        Assert.Null(view.Messages[1].Brief);
        Assert.Equal((StewardMessageKind.Trouble, "Codex 没有登录", true), (view.Messages[2].Kind, view.Messages[2].Text, view.Messages[2].Brief is null));
        Assert.Equal((StewardMessageKind.Upgrade, "会话整个存下来"), (view.Messages[3].Kind, view.Messages[3].Text));
        // One deleted since is only told of.
        Assert.Equal(["b2", null], view.Activity[0].Rows.Select(r => r.Brief));
        Assert.Equal(("07:45", new BriefTo("briefWechat", "微信", "经过微信", false, true)), (view.Setup.Brief.At, view.Setup.Brief.To.Single()));
        Assert.Null(new StewardView(Json.Parse("""{"brief":null,"noBrief":"还没有简报"}""")).Brief);
    }

    [Fact]
    public void The_one_picked_stays_through_news_until_another_is() => Run(async () =>
    {
        var (_, store, queries) = await Opened();
        await store.ShowBrief("b1");
        await store.ReadAll();
        await store.ShowBrief(store.View!.BriefRows[0]);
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
        Assert.True(store.Briefing);
        await store.WriteBrief();
        await writing;
        Assert.Equal((1, false, null), (service.Count("POST /api/steward/brief"), store.Briefing, store.Brief));
        Assert.Equal("latest", queries[^1]);
        service.Says(At + "/brief", """{"message":"模型没回"}""", HttpStatusCode.BadGateway);
        await store.WriteBrief();
        Assert.Equal(("简报没写成", false), (store.Root.Problems[^1].Problem.Context, store.Briefing));
    });

    [Fact]
    public void None_is_asked_for_when_the_server_says_it_cannot_be() => Run(async () =>
    {
        var (service, store, _) = await Opened(View.Replace("\"canWrite\":true", "\"canWrite\":false", StringComparison.Ordinal));
        await store.WriteBrief();
        Assert.False(store.Briefing);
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
        // Its time stays while it is off.
        Assert.True(await store.TurnBrief(store.View!.BriefRows[0], false));
        Assert.Equal(Json.Parse("""{"briefOn":false}"""), service.Sent[^1].Body);
        service.Says(At + "/settings", """{"message":"先连上微信"}""", HttpStatusCode.BadRequest);
        Assert.False(await store.BriefAt(9, 5, new Dictionary<string, bool> { ["briefWechat"] = true }));
    });

    [Fact]
    public void What_is_new_is_seen_only_before_the_person_and_told_once() => Run(async () =>
    {
        var (service, store, _) = await Opened();
        const string path = At + "/briefs/b2/seen";
        await store.ShowBrief((string?)null);
        store.Root.Open(new Screen.Steward());
        await store.SeeBrief();
        Assert.Equal(0, service.Count("POST " + path));
        store.Root.InFront = true;
        store.Tab = StewardTab.Today;
        await store.SeeBrief();
        Assert.Equal(0, service.Count("POST " + path));
        store.Tab = StewardTab.Briefs;
        // Not taken, it is told again; taken, not.
        await store.SeeBrief();
        service.Says(path, "{}");
        await store.SeeBrief();
        await store.SeeBrief();
        Assert.Equal(2, service.Count("POST " + path));
        Assert.Empty(store.Root.Problems);
    });

    [Fact]
    public void One_more_is_asked_for_in_the_box() => Run(async () =>
    {
        var (_, store, _) = await Opened();
        store.Draft = "写了一半";
        store.AskForBrief();
        Assert.Equal((new BriefPage.More(), StewardTab.Briefs, null, 1, "写了一半"), (store.BriefPage, store.Tab, store.BriefShown, store.Written, store.Draft));
        // Over the conversation the panel stays to be read.
        store.Over = true;
        store.AskForBrief();
        Assert.Equal(1, store.Written);
        await store.ShowBrief(store.View!.BriefRows[0]);
        Assert.Equal("每日简报", store.BriefShown?.Name);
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
