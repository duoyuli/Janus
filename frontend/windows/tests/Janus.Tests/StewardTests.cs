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
                {"id":"a1","label":"跟进","text":"发报表","canUndo":true,"undo":{"do":"撤销","done":"已撤销"}}],
               "looked":[{"preset":"github","line":"查了 GitHub 2 次"}],"pages":{"line":"参考了","help":"h","pages":[{"page":"张三"}]},
               "acts":[{"icon":"exclamationmark.triangle","spans":[{"text":"没有派出「修白屏」"}],"said":"","tail":"","tone":"amber"}],
               "calls":{"line":"看进展 1 次","acts":[{"icon":"eye","spans":[{"text":"看进展"}],"said":"","tail":""}]}},
              {"id":"3","kind":"team","text":"","parts":{"head":"问","src":"小周","title":"官网","words":"选哪个","run":"r2","open":"打开任务"}},
              {"id":"4","kind":"brief","text":"简报","parts":{"brief":"b1","open":"看"}},
              {"id":"5","kind":"moon","text":"新的一种"},
              {"id":"6","kind":"team","text":"","parts":{"head":"做好了","src":"回复","title":"官网","words":"## 好了","markdown":true,"solo":"c1","open":"打开对话"}}],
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
        Assert.Equal(("跟进 · 发报表", true, "撤销"), (reply.Kept[0].Line, reply.Kept[0].CanUndo, reply.Kept[0].Undo.Do));
        Assert.Equal("张三", Assert.Single(reply.Pages!.Value.Of).Title);
        Assert.Equal(("没有派出「修白屏」", true), (Assert.Single(reply.Acts).Words, reply.Acts[0].Loud));
        Assert.Equal(("看进展 1 次", "看进展"), (reply.Calls!.Value.Line, Assert.Single(reply.Calls.Value.Acts).Words));
        Assert.Null(news.Calls);
        Assert.Equal((new HandedOff("r2", Owner.Run, "打开任务"), "选哪个"), (news.News?.To, news.News?.Words));
        Assert.Equal((false, true), (news.News?.Markdown, view.Messages[5].News?.Markdown));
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
    public void A_project_has_a_switch_once_the_steward_works() => Run(async () =>
    {
        static string With(string step) => $$"""{"setup":{"step":{{step}}},"projects":{"rows":[{"id":"ledger","autoDispatch":true},{"id":"notes","autoDispatch":false}]} }""";
        var (_, waits) = await Opened(With("\"consent\""));
        Assert.Null(waits.Direct("ledger"));
        var (_, works) = await Opened(With("null"));
        Assert.Equal((true, false, null), (works.Direct("ledger"), works.Direct("notes"), works.Direct("gone")));
    });

    [Fact]
    public void It_starts_work_by_itself_only_once_the_person_agreed_and_stops_at_once() => Run(async () =>
    {
        const string settings = At + "/settings";
        var (service, store) = await Opened(View());
        service.Says(settings, "{}");
        Assert.False(await store.SetDirect("ledger", true));
        Assert.Equal(("让管家在「ledger」里直接开工？", "允许直接开工"), (service.Effects.Asked!.Title, service.Effects.Asked.Yes));
        Assert.DoesNotContain(service.Sent, s => s.Path == settings);
        service.Effects.Yes = true;
        Assert.True(await store.SetDirect("ledger", true));
        service.Effects.Yes = false;
        Assert.True(await store.SetDirect("ledger", false));
        Assert.Equal([true, false], service.Sent.Where(s => s.Path == settings).Select(s => s.Body["autoDispatch"]["ledger"].Bool));
        service.Says(settings, """{"message":"不行"}""", HttpStatusCode.BadRequest);
        Assert.False(await store.SetDirect("ledger", false));
    });

    [Fact]
    public void It_is_read_again_on_news_once_it_was_read() => Run(async () =>
    {
        var service = new FakeService();
        service.Says(At, View());
        var store = new StewardStore(service.Store());
        await store.Heard([new StreamNotice.Thing(StreamNotice.Things.Steward)]);
        Assert.Equal((0, "管家"), (service.Count("GET /api/steward"), store.Name));
        await store.Load();
        await store.Heard([new StreamNotice.Thing(StreamNotice.Things.Steward)]);
        await store.Heard([new StreamNotice.Thing(StreamNotice.Things.Library)]);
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
        Assert.Equal((StewardTab.Today, false, ""), (store.Tab, store.Full, store.Draft));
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

    [Fact]
    public void In_a_narrow_window_the_page_starts_without_the_panel_unless_a_tab_was_opened() => Run(async () =>
    {
        var (_, store) = await Opened(View());
        store.Place(narrow: true);
        Assert.Null(store.Tab);
        store.Tab = StewardTab.Today;
        store.Place(narrow: true);
        Assert.Equal(StewardTab.Today, store.Tab);

        // The first tab, opened before the page is there, is no less chosen than another.
        (_, store) = await Opened(View());
        store.Tab = StewardTab.Today;
        store.Place(narrow: true);
        Assert.Equal(StewardTab.Today, store.Tab);

        (_, store) = await Opened(View());
        store.Place(narrow: false);
        store.Place(narrow: true);
        Assert.Equal(StewardTab.Today, store.Tab);
    });

    // MARK: Handing work off

    private const string Handing = """
        {"name":"小管","setup":{"step":null},"messages":[],"talkable":true,"waiting":2,
         "projects":{"flow":[{"title":"你说一句","detail":"像平时一样"}],"note":"谁看得到什么","temporary":"临时对话","projectHub":{"who":{"employee":"project-hub"},"name":"小林","problem":null},"dispatchedNote":"最近 7 天",
          "drafts":[{"id":"d1","code":3,"project":"site","projectName":"官网","who":{"employee":"project-hub"},"whoName":"小林","title":"改首页","goal":"改首页\n按新稿","to":"交给官网项目的主控","how":"它先弄清背景","words":"把首页改了","at":"今天 9:00","hint":null},
                    {"id":"d2","code":"4","project":"","projectName":"临时对话","who":{"agent":"a2"},"whoName":"Codex","title":"查资料","goal":"查资料"}],
          "dispatched":[{"run":null,"solo":"s1","to":"和 小周 的对话","title":"查过的","state":"已回复","tone":"green","at":"昨天","via":"跟进"},{"run":"r1","solo":null,"title":"做过的","tone":"plaid"}]},
         "followUps":{"line":"3 条","note":"怎么用","temporaryWho":{"agent":"a1"},
          "open":[{"id":"f1","text":"发报表","state":"open","due":"昨天","overdue":true,"page":"王总","project":{"id":"site","name":"官网"},"sourceLabel":"项目记忆整理","suggest":{"employee":"e1","name":"小周"},"sent":null,"sendable":true,"goal":"替我发报表"},
                  {"id":"f2","text":"回邮件","state":"open","sendable":true,"goal":"回邮件","project":null,"suggest":null},
                  {"id":"f3","text":"交出去的","state":"open","sendable":false,"sent":{"to":"和 小周 的对话","line":"进行中","run":null,"solo":"s2","open":"看对话"}}],
          "settled":[{"id":"f4","text":"做过的","state":"done","closed":"今天完成"},{"id":"f5","text":"以后才有的","state":"parked","closed":"搁着"}]}}
        """;

    private static readonly Who Zhou = new Who.Single(new(One.Kind.Employee, "e1")), ProjectHub = new Who.Single(new(One.Kind.Employee, "project-hub")), Crew = new Who.Preset("crew"),
        Claude = new Who.Single(new(One.Kind.Agent, "a1")), Codex = new Who.Single(new(One.Kind.Agent, "a2"));

    private static async Task<(FakeService, StewardStore)> HandingOff()
    {
        var (service, store) = await Opened(Handing);
        service.Says("/api/setup", """
            {"agents":[{"id":"a1","name":"Claude"},{"id":"a2","name":"Codex"}],"employees":[{"id":"e1","name":"小周"},{"id":"project-hub","name":"小林"}],"presets":[{"id":"crew","name":"首页组"}],
             "projects":[{"id":"site","name":"官网","path":"/site","who":{"agent":"a1"}},{"id":"notes","name":"笔记","path":"/notes"}]}
            """);
        await store.Root.LoadSetup();
        return (service, store);
    }

    [Fact]
    public void The_view_says_what_was_handed_off_and_what_to_follow_up()
    {
        var view = new StewardView(Json.Parse(Handing));
        Assert.Equal(["你说一句：像平时一样", "谁看得到什么"], view.Handoffs.Flow);
        Assert.Equal([new("改首页\n按新稿", "site", ProjectHub), new Handoff("查资料", null, Codex)], view.Handoffs.Drafts.Select(d => d.Written));
        Assert.Equal([(("s1", Owner.Solo), Tone.Green), (("r1", Owner.Run), Tone.Gray)], view.Handoffs.Dispatched.Select(d => (d.Record, d.Tone)));
        Assert.Equal("3", view.Handoffs.Drafts[0].Code);
        Assert.Equal((ProjectHub, null), (view.Handoffs.ProjectHub, view.Handoffs.ProjectHubProblem));
        var gone = new StewardHandoffs(Json.Parse("""{"projectHub":{"who":null,"name":"项目主控","problem":"项目主控已删除"}}"""));
        Assert.Equal((null, "项目主控已删除"), (gone.ProjectHub, gone.ProjectHubProblem));
        var (due, plain, sent) = (view.FollowUps.Open[0], view.FollowUps.Open[1], view.FollowUps.Open[2]);
        Assert.Equal(["官网", "项目记忆整理"], due.About);
        Assert.Equal((new Handoff("替我发报表", "site", Zhou), new Handoff("回邮件", null, null)), (due.Suggested, plain.Suggested));
        Assert.Null(plain.Sent);
        Assert.Equal(("和 小周 的对话", "进行中", new HandedOff("s2", Owner.Solo, "看对话")), sent.Sent);
        // One settled in a way this app does not know is not open.
        Assert.Equal([FollowUpState.Done, FollowUpState.Closed], view.FollowUps.Settled.Select(f => f.State));
    }

    /// <summary>The page makes room for it once each time it is asked for, though it is in the conversation no more.</summary>
    [Fact]
    public void A_draft_looked_for_twice_is_looked_for_again()
    {
        var store = new StewardStore(new FakeService().Store());
        store.Seek("d1");
        store.Seek("d1");
        Assert.Equal(("d1", 2), (store.Sought, store.Seeks));
        store.Found("d2");
        Assert.Equal("d1", store.Sought);
        store.Found("d1");
        Assert.Equal((null, 2), (store.Sought, store.Seeks));
    }

    [Fact]
    public void A_draft_goes_with_only_what_the_person_changed() => Run(async () =>
    {
        var (service, store) = await HandingOff();
        var (site, loose) = (store.View!.Handoffs.Drafts[0], store.View.Handoffs.Drafts[1]);
        var send = At + "/dispatches/d1/send";
        store.Choose(site, site.Written with { Goal = "只改标题" });
        store.WriteGoal("d1", true);
        service.Says(send, """{"message":"项目没有了"}""", HttpStatusCode.BadRequest);
        await store.Dispatch(site);
        // Not taken: what was changed is still there.
        Assert.Equal(("只改标题", true, "没派出"), (store.Choice(site).Goal, store.Writing.Contains("d1"), store.Root.Problems[^1].Problem.Context));
        service.Says(send, "{}");
        await store.Dispatch(site);
        Assert.Equal(Json.Parse("""{"goal":"只改标题"}"""), service.Sent[^1].Body);
        Assert.Equal(("已交给小林", 0, 0), (store.Root.Toast, store.Changes.Count, store.Writing.Count));

        // To another place it goes with who does it there.
        service.Says(At + "/dispatches/d2/send", "{}");
        store.Choose(loose, loose.Written with { Project = "notes", Who = Crew });
        await store.Dispatch(loose);
        Assert.Equal(Json.Parse("""{"project":"notes","who":{"preset":"crew"}}"""), service.Sent[^1].Body);
        store.Move(site, null);
        await store.Dispatch(site);
        Assert.Equal(Json.Parse("""{"project":"","who":{"agent":"a1"}}"""), service.Sent[^1].Body);
        // Put back as it was, nothing is changed.
        store.Choose(site, site.Written with { Goal = "别的" });
        store.Choose(site, site.Written);
        Assert.Empty(store.Changes);
    });

    [Fact]
    public void A_draft_moved_asks_again_who_does_it_unless_that_is_the_project_hub() => Run(async () =>
    {
        var (_, store) = await HandingOff();
        var (site, loose) = (store.View!.Handoffs.Drafts[0], store.View.Handoffs.Drafts[1]);
        Assert.Equal((true, "小林", ("它先弄清背景", false)), (store.ToProjectHub(store.Choice(site)), store.Doer(site), store.Note(site)));
        Assert.Equal("交给官网项目的主控", store.Goes(site));
        store.Move(site, "notes");
        Assert.Equal((ProjectHub, "小林"), (store.Choice(site).Who, store.Doer(site)));
        // The server's sentence is of where it was.
        Assert.Equal($"交给{store.Place("notes")}的小林", store.Goes(site));
        store.Move(site, null);
        Assert.Equal((Claude, false, null), (store.Choice(site).Who, store.ToProjectHub(store.Choice(site)), store.Note(site)));
        store.Move(site, "site");
        Assert.Empty(store.Changes);

        // Whom the person named, they named for where it was.
        store.Move(loose, "notes");
        Assert.Equal((null, null, ("换了地方，重新选一下交给谁。", true)), (store.Choice(loose).Who, store.Doer(loose), store.Note(loose)));
        Assert.Equal($"{store.Place("notes")}，还没选交给谁", store.Goes(loose));
        store.Choose(loose, store.Choice(loose) with { Who = Crew });
        Assert.Equal($"在{store.Place("notes")}里交给首页组", store.Goes(loose));
        Assert.Equal(("首页组", null), (store.Doer(loose), store.Note(loose)));
        store.Move(loose, null);
        Assert.Equal(Codex, store.Choice(loose).Who);
    });

    [Fact]
    public void A_draft_for_a_project_hub_who_can_take_none_says_so() => Run(async () =>
    {
        var (service, store) = await HandingOff();
        service.Says(At, Handing.Replace("\"problem\":null", "\"problem\":\"项目主控的 Agent 停用了\"", StringComparison.Ordinal));
        await store.Load();
        Assert.Equal(("项目主控的 Agent 停用了", true), store.Note(store.View!.Handoffs.Drafts[0]));
    });

    [Fact]
    public void A_draft_let_go_is_offered_back_until_something_else_is_said() => Run(async () =>
    {
        var (service, store) = await HandingOff();
        service.Says(At + "/dispatches/d1/decline", "{}");
        service.Says(At + "/dispatches/d1/reopen", "{}");
        service.Says(At + "/dispatches/d2/decline", """{"message":"已经派出了"}""", HttpStatusCode.BadRequest);
        service.Says(At + "/messages", "{}");
        var (site, loose) = (store.View!.Handoffs.Drafts[0], store.View.Handoffs.Drafts[1]);
        await store.Decline(site);
        await store.Decline(loose);
        Assert.Equal([("d1", "改首页")], store.Declined);
        await store.Reopen("d1");
        Assert.Empty(store.Declined);
        Assert.Contains($"POST {At}/dispatches/d1/reopen", service.Asked);
        await store.Decline(site);
        store.Draft = "换一件事";
        await store.Send();
        Assert.Empty(store.Declined);
    });

    [Fact]
    public void What_it_did_with_work_is_read_apart_from_its_words()
    {
        static StewardMessage Read(string state) => new(Json.Parse($$$"""
            {"id":"m1","kind":"reply","text":"交给项目主控了","acts":[{"icon":"stop.circle","spans":[{"text":"停下「改导出」"}],"body":{"kind":"work","title":"还有 1 件","items":[{"id":"r_9","owner":"run","title":"导出","canStop":true}]}}],
             "dispatched":[{"id":"r_8","owner":"solo","title":"改首页","to":"交给官网项目的主控","state":{"text":"{{{state}}}","tone":"blue"}}],"asked":[{"key":"q1","line":"Codex 问你","you":true}]}
            """));
        var (before, after) = (Read("排队中"), Read("干活中"));
        Assert.Equal(("交给官网项目的主控", "干活中", "Codex 问你"), (after.Dispatched.Single().About, after.Dispatched.Single().State.Text, after.Asked.Single().Line));
        Assert.Equal("还有 1 件", Assert.IsType<Shown.Act.Under.Work>(after.Acts.Single().Body).Title);
        // The words stay as they were drawn while the work goes on.
        Assert.Equal(before.Words, after.Words);
        Assert.NotEqual(before, after);
    }

    [Fact]
    public void Stopping_what_a_chat_left_going_names_who_handed_that_out() => Run(async () =>
    {
        var (service, store) = await Opened("""{"messages":[]}""");
        await store.Stop(new(Json.Parse("""{"id":"w1","owner":"solo","title":"修正合计","canStop":true,"told":"项目主控"}""")));
        Assert.Equal("改到一半的内容留着，项目主控会知道它停了。", service.Effects.Asked!.Text);
        await store.Stop(new(Json.Parse("""{"id":"w2","owner":"solo","title":"改首页","canStop":true}""")));
        Assert.Equal($"改到一半的内容留着，{store.Name}会知道它停了。", service.Effects.Asked!.Text);
    });

    [Fact]
    public void What_work_asks_is_answered_from_the_conversation_and_goes_to_that_work() => Run(async () =>
    {
        const string message = """{"id":"m1","kind":"team","parts":{"head":"问","src":"小周","title":"改首页","words":""},"asked":[{"key":"q1","code":"#4","you":true,"from":[{"text":"改首页","open":{"kind":"record","id":"s1","owner":"solo"}}]}]}""";
        const string card = """{"key":"s1/q1","kind":"question","answerable":true,"of":{"id":"s1","owner":"solo","title":"改首页","by":{"id":"e1","name":"小周"}},"reply":{"body":{"type":"answer","key":"q1","answer":""},"pick":"answer","needs":[]}}""";
        var (service, store) = await Opened($$"""{"messages":[{{message}}],"cards":[{{card}}]}""");
        service.Says("/api/solos/s1/actions", "{}");
        var asked = store.View!.Messages[0].Asked[0];
        Assert.Equal("小周", asked.About(store.View.Cards)?.Of?.By.Name);
        // The person answered, and the view read after it has the request no more.
        service.Says(At, """{"messages":[{"id":"m1","kind":"team","asked":[{"key":"q1","face":{"id":"e1","name":"小周"},"answer":"你回答：3 次"}]}]}""");
        await store.Asks.Answer(asked.Card(store.View.Cards)!, "3 次");
        Assert.Contains("POST /api/solos/s1/actions", service.Asked);
        Assert.Empty(store.View.Cards);
        Assert.Equal("小周", store.View.Messages[0].Asked[0].Face?.Name);
    });

    [Fact]
    public void Who_does_it_follows_the_project_and_a_temporary_chat_is_with_one_person() => Run(async () =>
    {
        var (service, store) = await HandingOff();
        Assert.Equal([ProjectHub, ProjectHub, Zhou, Claude, Claude, Claude], [store.WhoIn("site", Zhou), store.WhoIn("notes", Crew), store.WhoIn(null, Zhou), store.WhoIn(null, ProjectHub), store.WhoIn(null, Crew), store.WhoIn(null, null)]);
        Assert.Equal(("临时对话", "官网", "旧项目"), (store.Place(null), store.Place("site"), store.Place("gone", "旧项目")));
        // Read again once an employee or an Agent changes: 项目主控 may have been put on one, or taken off it.
        foreach (var notice in new StreamNotice[] { new StreamNotice.Thing(StreamNotice.Things.Employees), new StreamNotice.Agent("a1") })
        {
            var asked = service.Asked.Count;
            await store.Heard([notice]);
            Assert.True(service.Asked.Count > asked);
        }
        var before = service.Asked.Count;
        await store.Heard([new StreamNotice.Thing(StreamNotice.Things.Library)]);
        Assert.Equal(before, service.Asked.Count);
    });

    [Fact]
    public void A_follow_up_is_passed_on_as_the_person_leaves_it() => Run(async () =>
    {
        var (service, store) = await HandingOff();
        var open = store.View!.FollowUps.Open;
        store.PassOn(open[1]);
        Assert.Equal(Claude, Assert.IsType<FollowUpSheet>(store.Root.Sheet).Send.Who);
        store.PassOn(open[0]);
        var send = Assert.IsType<FollowUpSheet>(store.Root.Sheet).Send;
        Assert.Equal((Zhou, false, null), (send.Who, send.Dirty, send.Missing));
        send.Goal = " ";
        Assert.NotNull(send.Missing);
        send.Goal = "发报表给王总";
        send.Move(null);
        Assert.Equal((null, Zhou, true), (send.To.Project, send.Who, send.Dirty));
        await send.Send();
        // Not taken, it stays open.
        Assert.IsType<FollowUpSheet>(store.Root.Sheet);
        service.Says(At + "/follow-ups/f1/send", "{}");
        await send.Send();
        Assert.Equal(Json.Parse("""{"goal":"发报表给王总","project":"","who":{"employee":"e1"}}"""), service.Sent[^1].Body);
        Assert.Equal((null, "已交给小周"), (store.Root.Sheet, store.Root.Toast));
    });

    [Fact]
    public void Settling_a_follow_up_says_whether_it_was_taken() => Run(async () =>
    {
        var (service, store) = await HandingOff();
        var due = store.View!.FollowUps.Open[0];
        Assert.False(await store.Mark(due, FollowUpState.Done));
        service.Says(At + "/follow-ups/f1", "{}");
        Assert.True(await store.Mark(due, FollowUpState.Dismissed));
        Assert.Equal("dismissed", service.Sent[^1].Body["state"].Str);
        await store.Drop(due);
        Assert.Contains("DELETE /api/steward/follow-ups/f1", service.Asked);
    });
}
