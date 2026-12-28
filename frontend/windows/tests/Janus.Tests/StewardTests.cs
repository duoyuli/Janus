using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The steward: what its page reads out of the server's view, setting it up, talking to it, undoing what it did.</summary>
public sealed class StewardTests
{
    private const string At = "/api/steward";

    private static string View(string setup = """{"step":null}""") => $$"""{"name":"小管","setup":{{setup}},"messages":[],"talkable":true}""";

    private static async Task<(FakeService, StewardStore)> Opened(string view)
    {
        var service = new FakeService();
        service.Says(At, view);
        var store = new StewardStore(service.Store());
        await store.Load();
        return (service, store);
    }

    private static Attachment Dot() => Attachment.Of([0x89, 0x50, 0x4E, 0x47], "点.png")!;

    [Fact]
    public void The_view_says_what_is_set_up_and_what_was_said()
    {
        var view = new StewardView(Json.Parse("""
            {"name":"Janus","setup":{"step":"consent","apis":[{"api":"openai","label":"OpenAI","detail":"d","urlHint":"u","modelHint":"m"}],"api":"openai","keySet":true,"consented":null},
             "working":"正在想","workingSince":1000,"failure":{"title":"额度用完"},"waiting":2,"wiki":{"status":{"note":"a","revisitNote":"b"}},
             "messages":[
              {"id":"1","kind":"user","text":"在吗","day":"今天","viaLabel":"微信","delivery":{"text":"没送到","ok":false},"images":[{"url":"/api/steward/images/1"}]},
              {"id":"2","kind":"reply","text":"在","kept":[
                {"id":"a1","label":"跟进","text":"发报表","canUndo":true,"undo":{"do":"撤销","done":"已撤销"},"run":null,"solo":null,"open":null},
                {"id":"a2","label":"转交","text":"改首页","open":"打开对话","solo":"s1","run":"r1"}],
               "looked":[{"preset":"github","line":"查了 GitHub 2 次"}],"pages":{"line":"参考了","help":"h","pages":[{"page":"张三"}]}},
              {"id":"3","kind":"team","text":"","parts":{"head":"问","src":"小周","title":"官网","words":"选哪个","run":"r2","open":"打开任务"}},
              {"id":"4","kind":"brief","text":"简报","parts":{"brief":"b1","open":"看"}},
              {"id":"5","kind":"moon","text":"新的一种"}],
             "activity":[{"day":"今天","rows":[
              {"id":"a1","line":"记了一条跟进","action":"undo","target":"a1","undone":false,"undo":{"do":"撤销","done":"已撤销"}},
              {"id":"b","line":"写了简报","action":"brief","target":"b1"}]}]}
            """));
        Assert.True(view.Setup.Holds);
        Assert.Equal("openai", Assert.Single(view.Setup.Apis).Id);
        Assert.Equal("正在想 · 5 秒", view.Working?.Line(6000));
        Assert.Equal("额度用完", view.Failure?.Title);
        Assert.Equal(("a", "b"), view.Keeping);
        var (mine, reply, news) = (view.Messages[0], view.Messages[1], view.Messages[2]);
        Assert.Equal(("微信", new StewardDelivery("没送到", false), "/api/steward/images/1"), (mine.Via, mine.Delivery, mine.Images[0]));
        Assert.Equal(("跟进 · 发报表", true, "撤销", null), (reply.Kept[0].Line, reply.Kept[0].CanUndo, reply.Kept[0].Undo.Do, reply.Kept[0].To));
        Assert.Equal(new HandedOff("s1", Owner.Solo, "打开对话"), reply.Kept[1].To);
        Assert.Equal("张三", Assert.Single(reply.Pages!.Value.Names));
        Assert.Equal((new HandedOff("r2", Owner.Run, "打开任务"), "选哪个"), (news.News?.To, news.News?.Words));
        // A brief's parts are no news, and a kind a newer server has shows as a reply.
        Assert.Equal((StewardMessageKind.Brief, null, StewardMessageKind.Reply), (view.Messages[3].Kind, view.Messages[3].News, view.Messages[4].Kind));
        Assert.Equal(["a1", null], view.Activity[0].Rows.Select(r => r.Undoes));
    }

    [Theory]
    [InlineData("\"model\"", true)]
    [InlineData("\"consent\"", true)]
    [InlineData("\"sources\"", false)]
    [InlineData("null", false)]
    public void The_page_waits_for_a_model_and_the_consent_alone(string step, bool holds) =>
        Assert.Equal(holds, new StewardSetup(Json.Parse($$"""{"step":{{step}}}""")).Holds);

    [Fact]
    public void It_is_read_again_on_news_once_it_was_read() => Run(async () =>
    {
        var service = new FakeService();
        service.Says(At, View());
        var store = new StewardStore(service.Store());
        await store.Heard(new StreamNotice.Thing(StreamNotice.Things.Steward));
        Assert.Equal((0, "管家"), (service.Count("GET /api/steward"), store.Name));
        await store.Load();
        await store.Heard(new StreamNotice.Thing(StreamNotice.Things.Steward));
        await store.Heard(new StreamNotice.Thing(StreamNotice.Things.Library));
        Assert.Equal((2, "小管"), (service.Count("GET /api/steward"), store.Name));
    });

    [Fact]
    public void What_is_sent_leaves_the_box_and_comes_back_when_it_was_not_answered() => Run(async () =>
    {
        var (service, store) = await Opened(View());
        (store.Draft, store.Images) = (" 记一下 ", [Dot()]);
        service.Says(At + "/messages", "{}");
        var sent = store.Send();
        Assert.True(store.Empty);
        await sent;
        var body = service.Sent.Single(s => s.Path == At + "/messages").Body;
        Assert.Equal(("记一下", "点.png"), (body["text"].Str, body["images"][0]["name"].Str));

        service.Says(At + "/messages", """{"message":"没有额度"}""", HttpStatusCode.BadGateway);
        (store.Draft, store.Images) = ("再记一条", [Dot()]);
        await store.Send();
        Assert.Equal(("再记一条", 1, "管家没回上"), (store.Draft, store.Images.Count, store.Root.Problems[^1].Problem.Context));
        // What was written meanwhile stays.
        sent = store.Send();
        store.Draft = "新写的";
        await sent;
        Assert.Equal(("新写的", 0), (store.Draft, store.Images.Count));
    });

    [Fact]
    public void Nothing_is_sent_with_nothing_written_or_before_it_can_be_talked_to() => Run(async () =>
    {
        var (service, store) = await Opened(View().Replace("true", "false", StringComparison.Ordinal));
        store.Draft = "在吗";
        await store.Send();
        service.Says(At, View());
        await store.Load();
        store.Draft = "  ";
        await store.Send();
        Assert.Empty(service.Sent);
    });

    [Fact]
    public void Undoing_says_what_could_not_come_back() => Run(async () =>
    {
        var (service, store) = await Opened(View());
        service.Says(At + "/activity/a1/undo", """{"left":["合同.pdf：原来的位置有同名文件"]}""");
        await store.Undo("a1");
        Assert.Equal("已撤销，有几项没能放回：合同.pdf：原来的位置有同名文件", store.Root.Toast);
        service.Says(At + "/activity/a1/undo", """{"message":"后来又改过"}""", HttpStatusCode.Conflict);
        await store.Undo("a1");
        Assert.Equal(("没撤销成", "后来又改过"), (store.Root.Problems[^1].Problem.Context, store.Root.Problems[^1].Problem.Title));
        Assert.Equal(3, service.Count("GET /api/steward"));
    });

    [Fact]
    public void Withdrawing_clearing_and_deleting_ask_first() => Run(async () =>
    {
        var (service, store) = await Opened(View());
        IEnumerable<string> Changes() => service.Asked.Where(a => !a.StartsWith("GET", StringComparison.Ordinal));
        await store.Consent(false);
        await store.Clear();
        await store.Forget();
        Assert.Empty(Changes());
        service.Effects.Yes = true;
        service.Says(At + "/consent", "{}");
        service.Says(At + "/messages", "{}");
        (store.Tab, store.Full, store.Draft) = (StewardTab.Activity, true, "写了一半");
        await store.Consent(false);
        await store.Clear();
        Assert.Equal("写了一半", store.Draft);
        await store.Forget();
        Assert.Equal((null, false, ""), (store.Tab, store.Full, store.Draft));
        Assert.Equal(["POST /api/steward/consent", "DELETE /api/steward/messages", "DELETE /api/steward"], Changes());
    });

    [Fact]
    public void Trying_the_model_says_what_it_answered_or_why_it_did_not() => Run(async () =>
    {
        var (service, store) = await Opened(View());
        service.Says(At + "/test", """{"reply":"你好","took":"1.2 秒"}""");
        var trying = store.Try();
        Assert.NotNull(store.Trying);
        await trying;
        Assert.Equal((null, new StewardTried(true, "模型回了「你好」· 1.2 秒")), (store.Trying, store.Tried));
        service.Says(At + "/test", """{"message":"密钥不对"}""", HttpStatusCode.BadRequest);
        await store.Try();
        Assert.Equal(new StewardTried(false, "没连上：密钥不对"), store.Tried);
        Assert.Empty(store.Root.Problems);
    });

    [Fact]
    public void The_model_is_saved_whole_and_its_key_is_kept_nowhere_after() => Run(async () =>
    {
        const string none = """{"step":"model","api":"openai","baseUrl":"","model":"","keySet":false}""";
        const string saved = """{"step":"consent","api":"openai","baseUrl":"http://127.0.0.1:9","model":"小模型","keySet":true}""";
        var (service, store) = await Opened(View(none));
        var form = new StewardModel(store, store.View!.Setup) { Model = "小模型", BaseUrl = "http://127.0.0.1:9" };
        Assert.True(form is { Dirty: true, CanSave: false });
        form.Key = "sk-1";
        Assert.True(form.CanSave);
        service.Says(At + "/settings", """{"message":"地址不对"}""", HttpStatusCode.BadRequest);
        await form.Save();
        // Not taken: what was filled in stays, a read meanwhile or not.
        form.Take(store.View.Setup);
        Assert.Equal(("小模型", "sk-1"), (form.Model, form.Key));
        service.Says(At + "/settings", "{}");
        service.Says(At, View(saved));
        await form.Save();
        Assert.Equal("sk-1", service.Sent[^1].Body["key"].Str);
        Assert.Equal(("", false, false), (form.Key, form.Dirty, form.CanSave));
        // Another model alone: the key kept is not sent, nor asked for.
        form.Model = "大模型";
        Assert.True(form.CanSave);
        await form.Save();
        Assert.True(service.Sent[^1].Body["key"].IsNull);
    });

    [Fact]
    public void What_is_put_into_the_box_waits_there_and_closing_the_panel_gives_the_page_back() => Run(async () =>
    {
        var (service, store) = await Opened(View());
        store.Write("记一下：");
        Assert.Equal(("记一下：", 1, 0), (store.Draft, store.Written, service.Sent.Count));
        (store.Tab, store.Full) = (StewardTab.Activity, true);
        store.Tab = null;
        Assert.False(store.Full);
    });
}
