using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>A delivery's card and the pages on it.</summary>
public sealed class DeliveryTests
{
    private static Json View(string review = """{"stage":"delivered","full":true,"tone":"amber","mergeWaits":true,"mergeNote":["还没有合并"]}""", bool live = true) => Json.Parse($$$"""
        {"live":{{{(live ? "true" : "false")}}},"review":{{{review}}},
         "deliveries":[{"n":1,"ts":1,"d":{"headline":"旧的"}},{"n":2,"seq":41,"ts":5000,"d":{"headline":"写好了","summary":"## 报告","changed":["a.md"]}}],
         "cards":[{"key":"k1","kind":"decision","title":"用哪个"},{"key":"k2","kind":"approval","title":"删除"}],
         "page":{"reviewLine":"等你","headings":{"result":"成果","decisions":"要你定的"},"changes":{"files":"改了 1 个文件","reports":[{"artifact":"a1","version":2,"title":"季报","meta":"v2","status":""}]},"issuesPage":null}}
        """);

    [Fact]
    public void The_card_is_the_latest_delivery_with_its_review()
    {
        var d = Delivery.Of(View())!;
        Assert.Equal((2, 2, 41, "写好了", true, true, true, false), (d.N, d.Count, d.Seq, d.Headline, d.Full, d.Waits, d.MergeWaits, d.Held));
        Assert.Equal(("季报", 2, null), (Assert.Single(d.Reports).Title, d.Reports[0].Version, d.IssuesPage));
        // An approval is not the delivery's to ask.
        Assert.Equal("k1", Assert.Single(d.Decisions).Key);
        Assert.Equal(d, Delivery.Of(View()));
    }

    [Fact]
    public void Folded_it_draws_no_decision_and_a_finished_task_is_not_held()
    {
        const string held = """{"stage":"held","full":false,"tone":"blue"}""";
        var d = Delivery.Of(View(held))!;
        Assert.Equal((true, false), (d.Held, d.Waits));
        Assert.Empty(d.Decisions);
        Assert.False(Delivery.Of(View(held, live: false))!.Held);
        Assert.Null(Delivery.Of(Json.Parse("""{"deliveries":[],"review":null}""")));
        Assert.Null(Delivery.Of(Json.Parse("{}")));
    }

    [Fact]
    public void Handing_back_goes_to_the_lead() => Run(async () =>
    {
        var record = new FakeRecord(new());
        var review = new DeliveryReview(new(record));
        await review.HandBack();
        await review.Finish();
        Assert.Equal([Json.Parse("""{"type":"handBack","subtask":"","member":"lead"}"""), Json.Parse("""{"type":"finish","subtask":"","member":"lead"}""")], record.Sent);
    });

    [Fact]
    public void What_the_lead_suggests_opens_in_the_shared_context_unsaved() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/setup", """{"projects":[{"id":"p","name":"账本","sharedContext":"旧的"}]}""");
        service.Says("/api/projects/p/shared-context/draft", """{"text":"旧的\n- 金额用分"}""");
        var record = new FakeRecord(service) { Project = ("p", "账本") };
        var review = new DeliveryReview(new(record));
        review.Show(Delivery.Of(Json.Parse("""{"deliveries":[{"n":1,"d":{"sharedContextSuggestions":["金额用分"]}}],"review":{"full":true}}""")));
        Assert.Null(review.Place);
        await record.Root.LoadSetup();
        Assert.Equal("账本", review.Place?.Name);
        await review.TakeSuggestions();
        Assert.Equal(("/api/projects/p/shared-context/draft", Json.Parse("""{"lines":["金额用分"]}""")), Assert.Single(service.Sent));
        Assert.Equal(new SharedContextSheet("p", "旧的\n- 金额用分"), record.Root.Sheet);
    });

    [Fact]
    public void A_team_put_together_for_this_once_can_be_kept_until_it_is() => Run(async () =>
    {
        var service = new FakeService();
        One a = new(One.Kind.Employee, "a"), b = new(One.Kind.Employee, "b");
        var record = new FakeRecord(service) { CrewNow = new(a, [new(a), new(b)]) };
        var review = new DeliveryReview(new(record));
        // Not known to be kept or not, before the presets were read.
        Assert.Null(review.ToKeep);
        await record.Root.LoadSetup();
        review.Keep();
        Assert.Equal(new PresetSheet("", "", record.CrewNow!), record.Root.Sheet);
        service.Says("/api/setup", """{"presets":[{"id":"x","name":"两个人","lead":{"employee":"a"},"seats":[{"employee":"b"},{"employee":"a"}]}]}""");
        await record.Root.LoadSetup();
        Assert.Null(review.ToKeep);
        Assert.Null(new DeliveryReview(new(new FakeRecord(service) { CrewNow = new(a, [new(a)]) })).ToKeep);
    });

    // MARK: Pages

    private const string Link = "/api/runs/r/artifacts/a1/link";

    [Fact]
    public void A_page_opens_at_the_service() => Run(async () =>
    {
        var service = new FakeService();
        service.Says(Link, """{"path":"/artifact/run/r/a1/2/key/"}""");
        var root = service.Store();
        await root.OpenArtifact("/api/runs/r", "a1");
        Assert.Equal("http://127.0.0.1:1/artifact/run/r/a1/2/key/", Assert.Single(service.Effects.Opened).AbsoluteUri);
    });

    [Theory]
    [InlineData("""{"path":"//elsewhere.example/a"}""", HttpStatusCode.OK)]
    [InlineData("""{"path":"https://elsewhere.example/a"}""", HttpStatusCode.OK)]
    [InlineData("""{"path":"file:///C:/Windows/System32/calc.exe"}""", HttpStatusCode.OK)]
    [InlineData("""{"message":"没有这一页"}""", HttpStatusCode.NotFound)]
    public void Nothing_else_opens_and_the_person_is_told(string answer, HttpStatusCode status) => Run(async () =>
    {
        var service = new FakeService();
        service.Says(Link, answer, status);
        var root = service.Store();
        await root.OpenArtifact("/api/runs/r", "a1");
        Assert.Empty(service.Effects.Opened);
        Assert.Equal("打不开这个页面", Assert.Single(root.Problems).Problem.Context);
    });

    [Theory]
    [InlineData("""{"run":"r","owner":"run","type":"artifact.published","artifact":"a1","version":2}""", "false", 1)]
    // The person has it in front of them: it goes on to the new version there.
    [InlineData("""{"run":"r","owner":"run","type":"artifact.published","artifact":"a1","version":2}""", "true", 0)]
    // Janus's own page of what is unresolved, and anything else that happens.
    [InlineData("""{"run":"r","owner":"run","type":"artifact.published","artifact":"a1"}""", "false", 0)]
    [InlineData("""{"run":"r","owner":"run","type":"artifact.answered","artifact":"a1","version":2}""", "false", 0)]
    public void A_page_opens_by_itself_when_an_agent_publishes_it(string content, string shown, int opened) => Run(async () =>
    {
        var service = new FakeService();
        service.Says(Link, $$"""{"path":"/artifact/run/r/a1/2/key/","shown":{{shown}}}""");
        service.Says("/api/solos/s/artifacts/last/link", """{"path":"/artifact/solo/s/last/1/key/","shown":false}""");
        var root = service.Store();
        await root.Boot();
        await Until(() => service.Streams.Count == 1, "the stream");
        await service.Streams[0].Say("ready", "{}");
        await service.Streams[0].Say("event", content);
        // One of a chat after it, which opens whatever the first did.
        await service.Streams[0].Say("event", """{"run":"s","owner":"solo","type":"artifact.published","artifact":"last","version":1}""");
        await Until(() => service.Effects.Opened.Any(o => o.AbsolutePath.Contains("/last/", StringComparison.Ordinal)), "the last page to open");
        Assert.Equal(opened, service.Effects.Opened.Count(o => o.AbsolutePath.Contains("/a1/", StringComparison.Ordinal)));
        Assert.Empty(root.Problems);
        root.Close();
    });

    [Fact]
    public void The_links_for_other_devices_are_copied() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/runs/r/artifacts/a1/devices", """{"about":"同一个网络能打开","list":[{"network":"局域网","host":"10.0.0.2","url":"http://10.0.0.2:1/a"}]}""");
        var root = service.Store();
        var links = await root.LinksOf("/api/runs/r", "a1");
        root.Copy(Assert.Single(links!.List));
        Assert.Equal(("http://10.0.0.2:1/a", "已复制链接"), (service.Effects.Copied, root.Toast));
        Assert.Null(await root.LinksOf("/api/runs/r", "gone"));
        Assert.Single(root.Problems);
    });
}
