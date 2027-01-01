using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The agents an agent handed work to by itself: what their lines say, and what opens from them.</summary>
public sealed class SubagentTests
{
    private const string Chat = "/api/solos/c", First = Chat + "/subagents/k1", Inner = Chat + "/subagents/k3";

    private static string Told(string id) => $$"""{"kind":"subagent","id":"{{id}}","label":"子 Agent","name":"查 {{id}}","state":"running","doing":"刚开始","start":1000,"opens":true}""";

    private static string View(int seq, string id, bool live) => $$$$"""
        {"seq":{{{{seq}}}},"live":{{{{(live ? "true" : "false")}}}},"run":{"kind":"chat","status":"running"},"events":[{"seq":1,"type":"subagent.spawned"}],"lines":{"1":{{{{Told(id)}}}}},
         "sessions":{"member:lead":{"mode":{"enabled":false},"rows":[{"kind":"item","id":1,"gap":"block","seq":1}]}}}
        """;

    private static FakeService Service()
    {
        var service = new FakeService();
        service.Says(Chat, """{"run":{"snapshot":{"members":[{"id":"lead","name":"小周"}]}},"seq":2,"live":true}""");
        service.Says(Chat + "/view", View(2, "k1", live: true));
        foreach (var path in new[] { First, Inner })
        {
            service.Says(path, """{"run":{"snapshot":{"members":[{"id":"lead","name":"查"}]}},"seq":0,"live":false}""");
            service.Says(path + "/view", View(9, "k3", live: false));
        }
        return service;
    }

    private static async Task<(RecordModel, AppStore)> Open(FakeService service)
    {
        var root = service.Store();
        root.Open(new Screen.Record("c", Owner.Solo));
        var records = new RecordStore(root);
        root.Listen(records);
        var chat = records.Shown!;
        await Until(() => chat.Loaded && service.Streams.Count > 0, "the chat");
        return (chat, root);
    }

    private static Line.Subagent In(RecordModel record) => Assert.IsType<Line.Subagent>(Assert.IsType<Row.Item>(Assert.Single(record.Lead.Rows)).Piece.Line);

    [Fact]
    public void A_line_says_how_it_stands()
    {
        var line = Assert.IsType<Line.Subagent>(Wire.Line.Of(Json.Parse("""{"kind":"subagent","id":"k","label":"子 Agent","name":"找文件","state":"failed","start":1000,"took":"3 秒","badge":{"text":"失败","tone":"red"},"said":"没找到"}""")));
        Assert.Equal(new("k", "子 Agent", "找文件", Wire.Line.Subagent.States.Failed, "", 1000, "3 秒", new("失败", Tone.Red), "没找到", false), line);
        Assert.False(line.AtWork);
        // One this app does not know how to tell.
        Assert.Equal(Wire.Line.Subagent.States.Untold, Assert.IsType<Line.Subagent>(Wire.Line.Of(Json.Parse("""{"kind":"subagent","state":"new"}"""))).State);
    }

    /// <summary>It is read where its record says, again when it did more or is done, and not for what another did.</summary>
    [Fact]
    public void All_it_did_opens_beside_the_conversation_and_follows() => Run(async () =>
    {
        var service = Service();
        var (chat, root) = await Open(service);
        chat.Open(In(chat));
        Assert.Equal(new PanelTab.Subagent("k1", "查 k1", null), chat.Panel.Open);
        var page = chat.Subagent!;
        await Until(() => page.Loaded, "its page");
        Assert.False(page.Live);
        int Reads() => service.Count($"GET {First}/view");
        var read = Reads();
        await service.Streams[0].Say("live", """{"seq":2,"previews":{"member:lead":{"subagents":{"k1":{"doing":"正在读 a.py","moved":1}}}}}""");
        await Until(() => Reads() > read, "it read again");
        Assert.Equal("正在读 a.py", chat.Lead.Preview!.Subagents["k1"]["doing"].Str);
        read = Reads();
        await service.Streams[0].Say("live", """{"seq":2,"previews":{"member:lead":{"subagents":{"k1":{"doing":"正在读 a.py","moved":1},"k2":{"doing":"b","moved":7}}}}}""");
        await Until(() => !chat.Lead.Preview!.Subagents["k2"].IsNull, "another's frame");
        await Task.Delay(450);
        Assert.Equal(read, Reads());
        await service.Streams[0].Say("live", """{"seq":2,"previews":{"member:lead":null}}""");
        await Until(() => Reads() > read, "how it ended");
        // It has no stream of its own.
        Assert.Single(service.Streams);
        Assert.DoesNotContain(service.Asked, a => a.Contains("/subagents/", StringComparison.Ordinal) && a.EndsWith("/stream", StringComparison.Ordinal));
        chat.Panel.Close();
        Assert.Null(chat.Subagent);
        root.Close();
        chat.Close();
    });

    [Fact]
    public void One_it_handed_work_to_opens_over_it_and_leads_back() => Run(async () =>
    {
        var service = Service();
        var (chat, root) = await Open(service);
        chat.Open(In(chat));
        await Until(() => chat.Subagent!.Loaded, "its page");
        chat.Subagent!.Open(In(chat.Subagent));
        var inner = Assert.IsType<PanelTab.Subagent>(chat.Panel.Open);
        Assert.Equal(["k1", "k3"], inner.Way.Select(s => s.Id));
        await Until(() => service.Count($"GET {Inner}/view") > 0, "the inner one's page");
        Assert.True(chat.Panel.Leave());
        Assert.Equal(new PanelTab.Subagent("k1", "查 k1", null), chat.Panel.Open);
        Assert.True(chat.Panel.Leave());
        Assert.Null(chat.Panel.Open);
        Assert.Null(chat.Subagent);
        root.Close();
        chat.Close();
    });
}
