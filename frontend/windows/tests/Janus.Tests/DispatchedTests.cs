using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>What a chat hands out: how it stands there, what of it waits on the person, and the record each piece is.</summary>
public sealed class DispatchedTests
{
    private const string Chat = "/api/solos/hub", Work = "/api/solos/w1";

    /// <summary>The chat, which asks nothing itself and handed out a chat and a task; the first waits for an approval.</summary>
    private const string View = """
        {"seq":2,"live":true,"run":{"kind":"chat","status":"running"},"events":[{"seq":3,"type":"work.dispatched"},{"seq":4,"type":"work.dispatched"},{"seq":5,"type":"message.delivered"}],
         "lines":{"3":{"kind":"dispatched","id":"w1"},"4":{"kind":"dispatched","id":"deleted"},
           "5":{"kind":"handedBack","id":"w2","people":[{"id":"a","name":"甲"}],"who":"产品研发","title":"升级依赖","line":"甲交回「升级依赖」：升好了","text":"# 升好了"}},
         "page":{"note":"只看不改，要改的派出去","copy":{"note":"在副本里改"},"dispatched":{"line":"1 件在做","waitingLine":"1 件等你","running":1,"waiting":1,"items":[
           {"id":"w1","owner":"solo","title":"修正合计","people":[{"id":"qiu","name":"求伯君"}],"who":"求伯君","state":{"text":"等你审批","tone":"amber"},"detail":"要运行命令","waiting":true,"canStop":true},
           {"id":"w2","owner":"run","title":"升级依赖","people":[{"id":"a","name":"甲"},{"id":"b","name":"乙"}],"who":"产品研发","state":{"text":"会话中","tone":"blue"},"detail":"","waiting":false,"canStop":true}]}},
         "cards":[{"kind":"approval","key":"w1/a","seq":7,"answerable":true,"diffs":[{"path":"/w/a.md","lines":[{"mark":"+","text":"一"}]}],
           "of":{"id":"w1","owner":"solo","title":"修正合计","people":[{"id":"qiu","name":"求伯君"}],"by":{"id":"qiu","name":"求伯君"},"folder":"/w"},
           "actions":[{"label":"允许一次","prominent":true,"body":{"type":"permission","key":"a","option":"yes"}}]}],
         "diffs":{"7":[{"path":"/hub/other.md","lines":[]}]},
         "sessions":{"member:lead":{"mode":{"enabled":true},"requests":[{"key":"w1/a","row":null}],"rows":[
           {"kind":"item","id":3,"gap":"block","seq":3},{"kind":"item","id":4,"gap":"block","seq":4},{"kind":"item","id":5,"gap":"block","seq":5}]}}}
        """;

    private static FakeService Service()
    {
        var service = new FakeService();
        service.Says(Chat, """{"run":{"snapshot":{"members":[{"id":"lead","name":"雷军","employee":"lei"}]}},"seq":2,"live":true}""");
        service.Says(Chat + "/view", View);
        service.Says(Chat + "/actions", "{}");
        foreach (var path in new[] { Work, "/api/runs/w1", "/api/runs/w2" })
        {
            service.Says(path, """{"run":{},"seq":9,"live":true}""");
            service.Says(path + "/view", """{"seq":9,"live":true,"sessions":{"member:lead":{"mode":{"enabled":true}}}}""");
            service.Says(path + "/actions", "{}");
        }
        return service;
    }

    private static async Task<(RecordModel, AppStore)> Open(FakeService service)
    {
        var root = service.Store();
        root.Open(new Screen.Record("hub", Owner.Solo));
        var records = new RecordStore(root);
        root.Listen(records);
        var hub = records.Shown!;
        await Until(() => hub.Loaded && service.Streams.Count > 0, "the chat");
        return (hub, root);
    }

    [Fact]
    public void A_chat_shows_what_it_handed_out_as_it_stands_and_what_came_back()
    {
        var view = new RecordView(Json.Parse(View));
        Assert.Equal(("1 件在做，1 件等你", 1, "只看不改，要改的派出去"), (view.Dispatched.Lines, view.Dispatched.Waiting, view.Note));
        Assert.Equal([("w1", Owner.Solo, "求伯君", true), ("w2", Owner.Run, "产品研发", false)], view.Dispatched.Items.Select(i => (i.Id, i.Owner, i.Who, i.Waiting)));
        // One deleted since has no card.
        Assert.Collection(Row.All(view.Session(SessionTarget.Lead).Rows, view, new Dictionary<int, bool>()),
            row => Assert.Equal(new Line.Dispatched("w1"), Assert.IsType<Row.Item>(row).Piece.Line),
            row => Assert.Equal(new Line.HandedBack("w2", [new("a", "甲", Hue.Grey, false, null)], "产品研发", "升级依赖", "甲交回「升级依赖」：升好了", "# 升好了", null), Assert.IsType<Row.Item>(row).Piece.Line));
        var none = new RecordView(Json.Parse("""{"page":{"dispatched":null,"copy":{"note":"在副本里改"}}}"""));
        Assert.Equal(("", 0, "在副本里改"), (none.Dispatched.Lines, none.Dispatched.Items.Count, none.Note));
    }

    [Fact]
    public void What_the_chat_told_the_one_who_does_it_is_not_the_persons()
    {
        var said = Assert.IsType<Line.Bubbles>(Line.Of(Json.Parse("""
            {"kind":"bubbles","items":[{"text":"改 CSV 导出","by":{"line":"项目主控派给 m1","people":[{"id":"hub","name":"项目主控"}]}},{"text":"列名改成中文","by":null},{"text":"旧的"}]}
            """)));
        Assert.Equal(["项目主控派给 m1", null, null], said.Items.Select(b => b.By?.Line));
        Assert.Equal("项目主控", said.Items[0].By!.People.Single().Name);
        // The steward has no page to lead back to, and the person's own words stand apart from what it wrote.
        var goal = new RecordView(Json.Parse("""{"page":{"goalBy":{"line":"管家派给团队「产品研发」","people":[],"words":"修一下白屏","back":false}}}""")).GoalBy!;
        Assert.Equal(("管家派给团队「产品研发」", 0, "修一下白屏", false), (goal.Line, goal.People.Count, goal.Words, goal.Back));
        Assert.Equal(Starter.Chat, new RecordRow(Json.Parse("""{"id":"w1","origin":"chat"}""")).From);
    }

    /// <summary>Events are counted by record: the seventh of the work is not the seventh of the chat.</summary>
    [Fact]
    public void A_request_of_the_work_is_not_taken_for_one_of_the_chats_own_events()
    {
        var view = new RecordView(Json.Parse(View));
        var card = Assert.Single(view.Cards);
        Assert.Null(view.Card(7));
        Assert.Equal(["/w/a.md"], view.Diffs(card).Select(d => d.Path));
        Assert.Equal(("求伯君", "/w"), (card.Of!.By.Name, card.Of.Folder));
    }

    [Fact]
    public void Its_answer_goes_to_the_work_and_not_to_the_chat() => Run(async () =>
    {
        var service = Service();
        var (hub, root) = await Open(service);
        var read = service.Count($"GET {Chat}/view");
        Assert.True(hub.AnswerDocked(hub.Lead, deny: false));
        await Until(() => service.Count($"GET {Chat}/view") > read, "the chat read again");
        var (path, body) = Assert.Single(service.Done, s => s.Path.EndsWith("/actions", StringComparison.Ordinal));
        Assert.Equal((Work + "/actions", "a", "yes"), (path, body["key"].Str, body["option"].Str));
        Assert.True(body["commandId"].Truthy && body["expectedSequence"].IsNull);
        root.Close();
        hub.Close();
    });

    [Fact]
    public void An_answer_the_work_refuses_can_be_given_again() => Run(async () =>
    {
        var service = Service();
        service.Says(Work + "/actions", """{"message":"不行"}""", HttpStatusCode.BadRequest);
        var (hub, root) = await Open(service);
        var card = hub.Lead.Waiting.Single().Card;
        await hub.Asks.Choose(card, card.Actions[0]);
        Assert.True(hub.Asks.Open(card));
        Assert.Equal("不行", Assert.Single(root.Problems).Problem.Title);
        root.Close();
        hub.Close();
    });

    private const string Asks = """
        {"seq":2,"live":true,"cards":[{"kind":"question","key":"q","answerable":true,"reply":{"body":{"type":"answer","key":"q","answer":""},"text":"answer","needs":[]}}],
         "sessions":{"member:lead":{"mode":{"enabled":true},"requests":[{"key":"q","row":null}]}}}
        """, AsksNothing = """{"seq":3,"live":true,"sessions":{"member:lead":{"mode":{"enabled":true}}}}""";

    /// <summary>What was typed in the composer before comes first.</summary>
    [Fact]
    public void What_was_being_written_on_a_request_settled_elsewhere_goes_into_the_composer() => Run(async () =>
    {
        var service = Service();
        service.Says(Chat + "/view", Asks);
        var (hub, root) = await Open(service);
        hub.Lead.Draft = "还有一件";
        hub.Asks.Note(hub.Lead.Waiting.Single().Card, "先别动");
        service.Says(Chat + "/view", AsksNothing);
        hub.News();
        await Until(() => hub.Lead.Waiting.Count == 0, "the request to go");
        Assert.Equal(("还有一件\n先别动", "这个请求不用回答了，你写的已移到输入框"), (hub.Lead.Draft, root.Toast));
        root.Close();
        hub.Close();
    });

    [Fact]
    public void An_answer_to_one_settled_elsewhere_has_the_page_read_again_and_its_words_stay() => Run(async () =>
    {
        var service = Service();
        service.Says(Chat + "/view", Asks);
        service.Says(Chat + "/actions", """{"ok":true,"settled":"answered","note":"别处已经回答了"}""");
        var (hub, root) = await Open(service);
        var card = hub.Lead.Waiting.Single().Card;
        hub.Asks.Note(card, "先别动");
        service.Says(Chat + "/view", AsksNothing);
        await hub.Asks.Answer(card);
        await Until(() => hub.Lead.Waiting.Count == 0, "the request to go");
        Assert.Equal("先别动", hub.Lead.Draft);
        root.Close();
        hub.Close();
    });

    /// <summary>A chat whose agent rests is not held by the service: only what others ask can be answered.</summary>
    [Fact]
    public void What_the_work_asks_waits_in_a_chat_that_rests_and_what_the_chat_asked_does_not()
    {
        var talk = new Conversation(SessionTarget.Lead);
        var own = """{"kind":"approval","key":"own","answerable":true}""";
        var json = View.Replace("\"live\":true", "\"live\":false", StringComparison.Ordinal).Replace("\"cards\":[", $"\"cards\":[{own},", StringComparison.Ordinal)
            .Replace("\"requests\":[", "\"requests\":[{\"key\":\"own\",\"row\":1},", StringComparison.Ordinal);
        talk.Take(new RecordView(Json.Parse(json)));
        Assert.Equal(["w1/a"], talk.Waiting.Select(w => w.Card.Key));
    }

    [Fact]
    public void Opened_it_is_a_record_of_its_own_beside_the_chat_and_closed_it_is_followed_no_more() => Run(async () =>
    {
        var service = Service();
        var (hub, root) = await Open(service);
        hub.Open(hub.View.Dispatched.Items[0]);
        var work = hub.Work!;
        Assert.Equal((new PanelTab.Work("w1", Owner.Solo), new PanelTab.Talk(), new Screen.Record("hub", Owner.Solo)), (hub.Panel.Open, work.Panel.Open, root.Screen));
        await Until(() => work.Loaded, "the work");
        work.Lead.Draft = "先别合并";
        // What it opens shows in the same place, and the way back is its conversation.
        work.ShowChanges();
        Assert.Equal((new PanelTab.Changes(), new PanelTab.Work("w1", Owner.Solo)), (work.Panel.Open, hub.Panel.Open));
        work.Panel.Uncover();
        Assert.Equal(new PanelTab.Talk(), work.Panel.Open);
        Assert.False(work.Panel.Leave());

        Assert.True(hub.Panel.Leave());
        Assert.Null(hub.Work);
        Assert.True(work.Closed.IsCancellationRequested);
        hub.Open(hub.View.Dispatched.Items[0]);
        Assert.Equal("先别合并", hub.Work!.Lead.Draft);
        // From the panel another opens on a page of its own.
        hub.Work.Open(hub.View.Dispatched.Items[1]);
        Assert.Equal(new Screen.Record("w2", Owner.Run), root.Screen);
        root.Close();
        hub.Close();
        Assert.True(hub.Work.Closed.IsCancellationRequested);
    });

    [Fact]
    public void What_was_written_beside_the_chat_is_there_on_the_works_own_page() => Run(async () =>
    {
        var service = Service();
        var root = service.Store();
        root.Open(new Screen.Record("hub", Owner.Solo));
        var records = new RecordStore(root);
        await Until(() => records.Shown!.Loaded, "the chat");
        records.Shown!.Open(records.Shown.View.Dispatched.Items[0]);
        records.Shown.Work!.Lead.Draft = "先别合并";
        root.Open(new Screen.Record("w1", Owner.Solo));
        Assert.Equal(("w1", "先别合并"), (records.Shown.Id, records.Shown.Lead.Draft));
        root.Close();
        records.Close();
    });

    [Fact]
    public void A_piece_others_joined_is_opened_as_the_task_it_became() => Run(async () =>
    {
        var service = Service();
        var (hub, root) = await Open(service);
        hub.Open(hub.View.Dispatched.Items[0]);
        service.Says(Chat + "/view", View.Replace("\"seq\":2", "\"seq\":3", StringComparison.Ordinal).Replace("\"id\":\"w1\",\"owner\":\"solo\"", "\"id\":\"w1\",\"owner\":\"run\"", StringComparison.Ordinal));
        hub.Heard("hub");
        await Until(() => hub.Work?.Owner == Owner.Run, "the task");
        Assert.Equal(new PanelTab.Work("w1", Owner.Run), hub.Panel.Open);
        root.Close();
        hub.Close();
    });

    [Fact]
    public void One_deleted_meanwhile_leaves_the_panel() => Run(async () =>
    {
        var service = Service();
        var (hub, root) = await Open(service);
        hub.Open(hub.View.Dispatched.Items[0]);
        service.Says(Chat + "/view", """{"seq":3,"live":true,"page":{"dispatched":null}}""");
        hub.Heard("hub");
        await Until(() => hub.Work is null, "the panel to close");
        Assert.Null(hub.Panel.Open);
        root.Close();
        hub.Close();
    });

    [Fact]
    public void News_of_the_chat_has_it_read_again_and_news_of_others_does_not() => Run(async () =>
    {
        var service = Service();
        var (hub, root) = await Open(service);
        await Task.Delay(100);
        var read = service.Count($"GET {Chat}/view");
        hub.Heard("w2");
        await Task.Delay(500);
        Assert.Equal(read, service.Count($"GET {Chat}/view"));
        hub.Heard("hub");
        await Until(() => service.Count($"GET {Chat}/view") > read, "the chat read again");
        root.Close();
        hub.Close();
    });

    [Fact]
    public void A_chat_opened_beside_it_has_its_session_opened_too() => Run(async () =>
    {
        var service = Service();
        service.Says(Work + "/view", """{"seq":9,"live":true,"run":{"kind":"chat"},"sessions":{"member:lead":{"mode":{"enabled":true}}}}""");
        var (hub, root) = await Open(service);
        await Until(() => service.Opened.Any(), "its own session");
        hub.Panel.Show(new PanelTab.Work("w1", Owner.Solo));
        await Until(() => service.Opened.Count() == 2, "the session of the one beside it");
        Assert.Equal([Chat + "/actions", Work + "/actions"], service.Opened);
        root.Open(new Screen.Inbox());
        root.GoBack();
        await Until(() => service.Opened.Count() == 4, "both asked again");
        Assert.Equal([Chat + "/actions", Work + "/actions"], service.Opened.Skip(2).Order(StringComparer.Ordinal));
        root.Close();
        hub.Close();
    });

    [Fact]
    public void Stopping_one_asks_first_and_is_said_to_that_one() => Run(async () =>
    {
        var service = Service();
        var (hub, root) = await Open(service);
        var (chat, task) = (hub.View.Dispatched.Items[0], hub.View.Dispatched.Items[1]);
        await hub.Stop(chat);
        Assert.Equal(("停下「修正合计」？", "改到一半的内容留着，雷军会知道它停了。"), (service.Effects.Asked!.Title, service.Effects.Asked.Text));
        Assert.Empty(service.Done);
        service.Effects.Yes = true;
        await hub.Stop(chat);
        await hub.Stop(task);
        Assert.Equal([(Work + "/actions", "interrupt"), ("/api/runs/w2/actions", "cancel")], service.Done.Select(s => (s.Path, s.Body["type"].Str)));
        root.Close();
        hub.Close();
    });

    /// <summary>All of it is listed under the chat once asked for, and follows what changes; folded and opened again it starts with the latest.</summary>
    [Fact]
    public void All_of_it_is_listed_under_its_chat_once_asked_for() => Run(async () =>
    {
        var service = new FakeService();
        void Has(params string[] ids) => service.Answers["/api/records"] = request =>
        {
            Assert.Contains("chat=hub&", request.RequestUri!.Query, StringComparison.Ordinal);
            return (HttpStatusCode.OK, $$"""{"records":[{{string.Join(',', ids.Select(id => $$"""{"id":"{{id}}"}"""))}}],"next":null}""");
        };
        var side = new SidebarModel(new Defaults(), service.Api);
        Many<RecordRow> latest = [new(Json.Parse("""{"id":"w3"}""")), new(Json.Parse("""{"id":"w2"}"""))];
        string Shown() => string.Join(' ', side.Shown("hub", latest).Select(r => r.Id));
        var told = 0;
        side.Changed += what => told += what == nameof(SidebarModel.Whole) ? 1 : 0;
        side.Unfold("hub");

        // What cannot be read leaves the latest where they are, with why, and is read once it can be.
        service.Gone = true;
        await side.ShowAll("hub");
        Assert.Equal(("w3 w2", true, true), (Shown(), side.Whole("hub")!.Problem is not null, told > 0));
        service.Gone = false;
        Has("w3", "w2", "w1");
        await side.Whole("hub")!.Retry();
        Assert.Equal(("w3 w2 w1", null), (Shown(), side.Whole("hub")!.Problem));
        Has("w4", "w3", "w2", "w1");
        await side.ListsRead();
        Assert.Equal("w4 w3 w2 w1", Shown());

        side.Unfold("hub");
        side.Unfold("hub");
        Assert.Equal(("w3 w2", null), (Shown(), side.Whole("hub")));
        await side.ShowAll("hub");
        Has();
        await side.ListsRead();
        Assert.Null(side.Whole("hub"));
        var asked = service.Asked.Count;
        await side.ListsRead();
        Assert.Equal(asked, service.Asked.Count);
    });

    [Fact]
    public void In_the_sidebar_it_is_under_its_chat_and_folded_until_that_is_opened()
    {
        var side = new SidebarView(Json.Parse("""{"projects":[{"id":"p","records":[{"id":"hub","owner":"solo","under":{"waiting":1,"records":[{"id":"w1","owner":"solo"}],"more":2}},{"id":"alone","owner":"solo","under":null}]}]}"""));
        var (hub, alone) = (side.Projects[0].Records[0], side.Projects[0].Records[1]);
        Assert.Equal((1, 2, null), (hub.Under!.Waiting, hub.Under.More, alone.Under));
        Assert.Equal(["hub", "w1", "alone"], side.All.Select(r => r.Id));
        var defaults = new Defaults();
        var kept = new SidebarModel(defaults, new FakeService().Api);
        Assert.Empty(kept.Unfolded);
        kept.Unfold("hub");
        Assert.Equal(["hub"], new SidebarModel(defaults, new FakeService().Api).Unfolded);
        kept.Unfold("hub");
        Assert.Empty(new SidebarModel(defaults, new FakeService().Api).Unfolded);
    }

    [Fact]
    public void Folded_the_row_ends_with_what_waits_under_it_unless_it_waits_itself()
    {
        static RecordRow Chat(int waiting, string label) => new(Json.Parse($$"""{"id":"hub","waiting":{{waiting}},"time":"14:32","under":{"waiting":1,"label":"{{label}}","records":[],"more":0} }"""));
        Assert.Equal(("等你审批", true), Chat(0, "等你审批").End(folded: true));
        Assert.Equal(("14:32", false), Chat(0, "等你审批").End(folded: false));
        Assert.Equal(("14:32", true), Chat(1, "等你审批").End(folded: true));
        Assert.Equal(("14:32", false), Chat(0, "").End(folded: true));
        Assert.Equal(("14:32", false), new RecordRow(Json.Parse("""{"id":"alone","time":"14:32","under":null}""")).End(folded: true));
    }

    /// <summary>It is answered where it is asked, and opened where the person talks about it.</summary>
    [Fact]
    public void What_waits_in_the_inbox_opens_the_chat_that_handed_it_out()
    {
        var entry = new InboxEntry(Json.Parse("""{"key":"w1/a","run":"w1","owner":"run","at":{"id":"hub","owner":"solo"}}"""));
        Assert.Equal((new OpensAt("hub", Owner.Solo), "w1", Owner.Run), (entry.At, entry.Record, entry.Owner));
        Assert.Equal(new OpensAt("w1", Owner.Run), new InboxEntry(Json.Parse("""{"key":"w1/a","run":"w1","owner":"run"}""")).At);
    }
}
