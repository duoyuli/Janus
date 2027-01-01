using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;

namespace Janus.Tests;

public sealed class RecordTests
{
    private const string Path = "/api/solos/s1";

    /// <summary>A chat at event <paramref name="seq"/> whose conversation is <paramref name="replies"/>, each a reply at 2, 3, ….</summary>
    private static string View(int seq, bool live = true, params string[] replies) => Json.Of(("seq", seq), ("live", live), ("run", Json.Of(("kind", "chat"), ("status", "running"))),
        ("events", Json.List(replies.Select((r, i) => Json.Of(("seq", i + 2), ("type", "member.message"), ("data", Json.Of(("text", r))))))),
        ("sessions", Json.Of(("member:lead", Json.Of(("mode", Json.Of(("enabled", true))),
            ("rows", Json.List(replies.Select((_, i) => Json.Of(("kind", "text"), ("id", i + 2), ("events", Json.List([i + 2])), ("reply", true)))))))))).ToString();

    private static FakeService Service(int seq, params string[] replies)
    {
        var service = new FakeService();
        service.Says(Path, $$$"""{"run":{"snapshot":{"members":[{"id":"lead","name":"小周","employee":"zhou"}]}},"seq":{{{seq}}},"live":true}""");
        service.Says(Path + "/view", View(seq, true, replies));
        return service;
    }

    private static RecordModel Open(FakeService service, out AppStore root)
    {
        root = service.Store();
        var model = new RecordModel(root, "s1", Owner.Solo)
        {
            Burst = TimeSpan.FromMilliseconds(5), Spacing = TimeSpan.FromMilliseconds(5), Backoff = TimeSpan.FromMilliseconds(20),
        };
        _ = model.Follow();
        return model;
    }

    private static IEnumerable<string> Replies(RecordModel model) => model.Lead.Rows.OfType<Row.Text>().Select(r => r.Words);

    [Fact]
    public void A_chat_is_read_and_follows_its_stream() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded && service.Streams.Count == 1, "the chat");
        Assert.Equal(["你好"], Replies(model));
        Assert.Equal("小周", model.Who("lead").Name);

        service.Says(Path + "/view", View(3, true, "你好", "在"));
        await service.Streams[0].Write("""data: {"seq":3,"type":"member.message"}""" + "\n\n");
        await OneThread.Until(() => Replies(model).Count() == 2, "the second reply");
        model.Close();
    });

    /// <summary>How full its context is changes with no event of its own: the stream says so, and the view is read again.</summary>
    [Fact]
    public void The_view_is_read_again_when_the_stream_says_it_reads_otherwise() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded && service.Streams.Count == 1, "the chat");
        service.Says(Path + "/view", View(2, true, "你好", "在"));
        await service.Streams[0].Say("live", """{"seq":2,"previews":{}}""");
        await Task.Delay(50);
        Assert.Single(Replies(model));
        await service.Streams[0].Say("live", """{"seq":2,"previews":{},"view":true}""");
        await OneThread.Until(() => Replies(model).Count() == 2, "the view as it is now");
        model.Close();
    });

    /// <summary>Drawn beside its own record, a reply would show twice; taken away before, the conversation would jump.</summary>
    [Fact]
    public void What_is_being_written_goes_in_the_moment_its_record_does() => OneThread.Run(async () =>
    {
        var service = Service(1);
        var model = Open(service, out _);
        await OneThread.Until(() => service.Streams.Count == 1, "the stream");
        await service.Streams[0].Say("live", """{"seq":1,"previews":{"member:lead":{"text":"正在写"}}}""");
        await OneThread.Until(() => model.Lead.Preview?.Text == "正在写", "the preview");

        var seen = new List<(int Rows, bool Preview)>();
        model.Lead.Changed += _ => seen.Add((model.Lead.Rows.Count, model.Lead.Preview is not null));
        await service.Streams[0].Say("live", """{"seq":2,"previews":{"member:lead":null}}""");
        await Task.Delay(50);
        Assert.NotNull(model.Lead.Preview);

        service.Says(Path + "/view", View(2, true, "正在写完"));
        await service.Streams[0].Write("""data: {"seq":2,"type":"member.message"}""" + "\n\n");
        await OneThread.Until(() => model.Lead.Rows.Count == 1, "the record");
        Assert.Null(model.Lead.Preview);
        Assert.DoesNotContain((1, true), seen);
        model.Close();
    });

    [Fact]
    public void A_missed_event_and_an_ended_stream_read_it_again() => OneThread.Run(async () =>
    {
        var service = Service(1);
        var model = Open(service, out _);
        await OneThread.Until(() => service.Streams.Count == 1, "the stream");
        await service.Streams[0].Write("""data: {"seq":5}""" + "\n\n");
        await OneThread.Until(() => service.Streams.Count == 2, "the stream after a gap");
        service.Streams[1].End();
        await OneThread.Until(() => service.Streams.Count == 3, "the stream after the end");
        model.Close();
    });

    /// <summary>Only what the person asked for opens with their words: a consolidation has none, and would open with an empty bubble.</summary>
    [Fact]
    public void Only_a_task_opens_with_what_was_asked()
    {
        static bool Task(string kind) => new RecordView(Json.Parse($$"""{"run":{"kind":"{{kind}}"} }""")).Task;
        Assert.Equal((true, false, false, false), (Task("goal"), Task("chat"), Task("loop"), Task("consolidation")));
    }

    [Fact]
    public void A_chat_says_how_it_stands_only_when_that_waits_on_the_person()
    {
        static string? Said(string kind, string tone, string more = "") =>
            new RecordView(Json.Parse($$"""{"run":{"kind":"{{kind}}","status":"running"},"capsule":{"text":"说法","tone":"{{tone}}"}{{more}}}""")).Standing?.Text;
        Assert.Equal((null, null, "说法"), (Said("chat", "blue"), Said("chat", "amber"), Said("chat", "amber", ""","cards":[{}]""")));
        Assert.Equal("说法", Said("run", "blue"));
    }

    [Fact]
    public void One_that_cannot_be_read_says_why_and_comes_when_it_can() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Gone = true;
        var model = Open(service, out _);
        await OneThread.Until(() => model.Failure is not null, "the failure");
        Assert.Equal("打不开这个任务", model.Failure!.Context);
        service.Gone = false;
        await OneThread.Until(() => model.Loaded, "the chat");
        Assert.Null(model.Failure);
        model.Close();
    });

    /// <summary>A chat whose agent writes all the while: each request finds its log one further, and an action is judged as the service does.</summary>
    private static (FakeService Service, HashSet<string> Did) Busy()
    {
        var service = Service(2, "你好");
        var (seq, did) = (2, new HashSet<string>());
        service.Answers[Path] = _ => (HttpStatusCode.OK, $$$"""{"run":{"snapshot":{"members":[{"id":"lead","name":"小周","employee":"zhou"}]}},"seq":{{{++seq}}},"live":true}""");
        service.Answers[Path + "/view"] = _ => (HttpStatusCode.OK, View(++seq, true, "你好"));
        service.Answers[Path + "/actions"] = _ =>
        {
            seq++;
            var body = service.Sent[^1].Body;
            if (body["expectedSequence"].Int is { } expected && expected != seq) return (HttpStatusCode.Conflict, """{"message":"状态已变化"}""");
            if (body["type"].Str != "open") did.Add(body["commandId"].Str);
            return (HttpStatusCode.OK, "{}");
        };
        return (service, did);
    }

    [Fact]
    public void An_action_goes_through_while_the_agent_writes() => OneThread.Run(async () =>
    {
        var (service, did) = Busy();
        var model = Open(service, out var root);
        await OneThread.Until(() => model.Loaded, "the chat");
        string[] kinds = ["message", "retract", "control", "interrupt", "takeOver", "handBack", "rename", "quota", "approve", "pause", "cancel"];
        foreach (var kind in kinds) Assert.True(await model.Act(Json.Of(("type", kind), ("member", "lead"))), kind);
        Assert.Equal(kinds, service.Done.Where(s => s.Path == Path + "/actions").Select(s => s.Body["type"].Str));
        Assert.Equal(kinds.Length, did.Count);
        Assert.Empty(root.Problems);
        model.Close();
    });

    /// <summary>It may have met the record between two states. As the same command, a service that had begun it does not do it twice.</summary>
    [Fact]
    public void A_message_the_records_state_refuses_is_sent_once_more() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out var root);
        await OneThread.Until(() => model.Loaded, "the chat");
        var refused = 0;
        service.Answers[Path + "/actions"] = _ => refused++ > 0 ? (HttpStatusCode.OK, "{}") : (HttpStatusCode.Conflict, """{"message":"任务正在开始"}""");
        model.Lead.Draft = "再说一句";
        await model.Send(model.Lead);
        var sent = service.Sent.Where(s => s.Path == Path + "/actions").Select(s => s.Body).ToList();
        Assert.Equal(2, sent.Count);
        Assert.Single(sent.Select(b => b["commandId"].Str).Distinct());
        Assert.Equal(("message", "lead", "再说一句"), (sent[1]["type"].Str, sent[1]["member"].Str, sent[1]["text"].Str));
        Assert.Equal(("", 1), (model.Lead.Draft, model.Lead.Sent));
        Assert.Empty(root.Problems);
        model.Close();
    });

    [Fact]
    public void What_the_record_rules_out_is_told_in_the_services_words() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out var root);
        await OneThread.Until(() => model.Loaded, "the chat");
        service.Says(Path + "/actions", """{"message":"任务已经不在排队了"}""", HttpStatusCode.Conflict);
        Assert.False(await model.Act(Json.Of(("type", "start"))));
        Assert.Equal(2, service.Sent.Count(s => s.Path == Path + "/actions"));
        Assert.Equal("任务已经不在排队了", Assert.Single(root.Problems).Problem.Title);
        model.Close();
    });

    private static readonly Screen Chat = new Screen.Record("s1", Owner.Solo);

    private static async Task<(AppStore, RecordStore, RecordModel)> Shown(FakeService service)
    {
        var root = service.Store();
        var records = new RecordStore(root);
        root.Open(Chat);
        var model = records.Shown!;
        await OneThread.Until(() => model.Loaded && service.Streams.Count == 1, "the chat");
        return (root, records, model);
    }

    [Fact]
    public void What_was_written_is_there_after_another_page_and_it_goes_on_meanwhile() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var (root, records, model) = await Shown(service);
        model.Lead.Draft = "写了一半";
        root.Open(new Screen.Inbox());
        Assert.Null(records.Shown);
        service.Says(Path + "/view", View(3, true, "你好", "在"));
        await service.Streams[0].Write("""data: {"seq":3,"type":"member.message"}""" + "\n\n");
        await OneThread.Until(() => Replies(model).Count() == 2, "the reply that came meanwhile");
        root.GoBack();
        Assert.Same(model, records.Shown);
        Assert.Equal("写了一半", records.Shown!.Lead.Draft);
        Assert.Equal(1, service.Count("GET " + Path));
        // Another record takes its place.
        root.Open(new Screen.Record("s2", Owner.Solo));
        Assert.True(model.Closed.IsCancellationRequested);
        Assert.NotSame(model, records.Shown);
        records.Close();
    });

    /// <summary>A session that closed, as when its Agent could not start, opens again when the person comes back to the chat, and not behind another page.</summary>
    [Fact]
    public void A_chats_session_is_opened_each_time_the_person_comes_to_it() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Says(Path + "/actions", "{}");
        var (root, records, model) = await Shown(service);
        await OneThread.Until(() => service.Opened.Count() == 1, "the session asked to open");
        root.Open(new Screen.Inbox());
        await model.Reread();
        await Task.Delay(50);
        Assert.Equal([Path + "/actions"], service.Opened);
        root.GoBack();
        await OneThread.Until(() => service.Opened.Count() == 2, "it asked again");
        // Reading it anew is not coming to it.
        await model.Reread();
        await Task.Delay(50);
        Assert.Equal([Path + "/actions", Path + "/actions"], service.Opened);
        Assert.Empty(root.Problems);
        records.Close();
    });

    [Fact]
    public void A_task_is_not_asked_to_open_a_session() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Says(Path + "/view", View(2, true, "你好").Replace("\"kind\":\"chat\"", "\"kind\":\"task\"", StringComparison.Ordinal));
        var (root, records, _) = await Shown(service);
        root.Open(new Screen.Inbox());
        root.GoBack();
        await Task.Delay(50);
        Assert.Empty(service.Opened);
        records.Close();
    });

    [Fact]
    public void A_delivery_is_seen_only_once_its_page_is_there_again() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var (root, records, _) = await Shown(service);
        root.InFront = true;
        root.Open(new Screen.Inbox());
        service.Says("/api/inbox", """{"pending":[{"key":"s1/d","run":"s1","owner":"solo","kind":"delivered"}]}""");
        service.Says("/api/inbox/marks", "{}");
        await root.Inbox.Refresh();
        await Task.Delay(50);
        Assert.Empty(service.Done);
        root.GoBack();
        await OneThread.Until(() => service.Sent.Any(s => s.Path == "/api/inbox/marks"), "the mark");
        records.Close();
    });

    [Fact]
    public void One_that_is_gone_is_not_asked_for_behind_another_page() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var (root, records, model) = await Shown(service);
        root.Open(new Screen.Inbox());
        service.Says(Path, """{"message":"没有"}""", HttpStatusCode.NotFound);
        _ = model.Reread();
        await OneThread.Until(() => model.Closed.IsCancellationRequested, "it to be left alone");

        // Deleted here.
        service.Says(Path, """{"run":{},"seq":2,"live":true}""");
        root.GoBack();
        var again = records.Shown!;
        Assert.NotSame(model, again);
        root.Open(new Screen.Inbox());
        root.Leave(Chat);
        Assert.True(again.Closed.IsCancellationRequested);
        records.Close();
    });

    [Fact]
    public void What_was_sent_goes_through_after_another_record_is_opened() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Says(Path + "/actions", "{}");
        var (root, records, model) = await Shown(service);
        await OneThread.Until(() => service.Opened.Any(), "its session asked to open");
        var refused = 0;
        service.Answers[Path + "/actions"] = _ => refused++ > 0 ? (HttpStatusCode.OK, "{}") : (HttpStatusCode.Conflict, """{"message":"任务正在开始"}""");
        model.Lead.Draft = "再说一句";
        var sending = model.Send(model.Lead);
        root.Open(new Screen.Record("s2", Owner.Solo));
        Assert.True(model.Closed.IsCancellationRequested);
        await sending;
        var sent = service.Done.Where(s => s.Path == Path + "/actions").Select(s => s.Body["commandId"].Str).ToList();
        Assert.Equal((2, 1), (sent.Count, sent.Distinct().Count()));
        // As from the review's own window, whose record the main one has left.
        Assert.True(await model.Act(Json.Of(("type", "message"))));
        Assert.Empty(root.Problems);
        records.Close();
    });

    [Fact]
    public void A_message_that_did_not_go_comes_back() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out var root);
        await OneThread.Until(() => model.Loaded, "the chat");
        service.Says(Path + "/actions", """{"message":"不行"}""", HttpStatusCode.BadRequest);
        model.Lead.Draft = "再说一句";
        await model.Send(model.Lead);
        Assert.Equal("再说一句", model.Lead.Draft);
        Assert.Equal("不行", root.Problems.Single().Problem.Title);

        var going = model.Send(model.Lead);
        model.Lead.Draft = "另一句";
        await going;
        Assert.Equal("另一句", model.Lead.Draft);
        model.Close();
    });

    private static readonly byte[] Png = [0x89, 0x50, 0x4E, 0x47, 1, 2, 3];

    [Fact]
    public void Pictures_go_with_a_message_and_come_back_with_it() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        service.Says(Path + "/actions", """{"message":"不行"}""", HttpStatusCode.BadRequest);
        Assert.True(model.Lead.Empty);
        model.Lead.Images = [Attachment.Of(Png, "草图.png")!];
        await model.Send(model.Lead);
        var sent = service.Sent.Last(s => s.Path == Path + "/actions").Body["images"].Array.Single();
        Assert.Equal((Convert.ToBase64String(Png), "草图.png", "image/png"), (sent["data"].Str, sent["name"].Str, sent["mimeType"].Str));
        Assert.Equal("草图.png", model.Lead.Images.Single().Name);
        model.Close();
    });

    [Fact]
    public void Only_a_picture_the_models_take_goes_as_it_is()
    {
        Assert.NotNull(Attachment.Of(Png, "a.png"));
        Assert.Null(Attachment.Of("BM123456"u8.ToArray(), "a.bmp"));
        Assert.Null(Attachment.Of([], "a.png"));
        Assert.Null(Attachment.Of([.. Png, .. new byte[Attachment.MaxBytes]], "a.png"));
    }

    private const string Commands = """
        {"rows":[{"label":"/review","detail":"看改动","group":"Agent","from":"Agent","completion":"/review ","caret":8},{"label":"/janus:mcp","detail":"","janus":"mcp","completion":""}],"note":"会变","later":1}
        """;

    [Fact]
    public void What_is_offered_is_for_what_is_written_now() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        var (chat, list) = (model.Lead, model.Lead.Suggestions);
        service.Says(Path + "/suggest", Commands);
        chat.Draft = "/";
        await OneThread.Until(() => list.Rows.Count == 2, "the commands");
        list.Move(-1);
        Assert.Equal(1, list.Index);
        list.Move(1);
        Assert.Equal(0, list.Index);

        // Closed, it stays so until something else is written.
        list.Close();
        Assert.Empty(list.Rows);
        chat.Draft = "/r";
        Assert.Equal(2, list.Rows.Count);
        await OneThread.Until(() => list.Now is not null, "the commands for more");

        service.Says(Path + "/suggest", """{"rows":[],"ghost":"<文件>"}""");
        list.Accept();
        Assert.Equal("/review ", chat.Draft);
        await OneThread.Until(() => list.Now?.Ghost == "<文件>", "what it still takes");
        model.Close();
    });

    private static Suggestions Files(string before, string after, params string[] names) =>
        new(before, after, [.. names.Select(n => new Suggestions.Row("@" + n, "", null, null, null, $"看@{n} {after}", n.Length + 3))], null, null, null, null);

    [Fact]
    public void A_list_of_a_letter_ago_stays_in_view_and_is_not_taken_from()
    {
        var taken = new List<string>();
        var list = new SuggestionList(r => taken.Add(r.Label));
        void Write(string text, int at)
        {
            list.Stand(new(text, at));
            list.For(text);
        }
        Write("看@m，谢谢", 3);
        list.Take(Files("看@m", "，谢谢", "a.md", "main.rs"));
        list.Move(1);
        Write("看@ma，谢谢", 4);
        Assert.Equal(2, list.Rows.Count);
        list.Accept();
        Assert.Empty(taken);
        // What was asked for a letter ago comes late.
        list.Take(Files("看@m", "，谢谢", "b.md"));
        Assert.Empty(taken);
        list.Take(Files("看@ma", "，谢谢", "main.rs", "mail.rs"));
        Assert.Equal(["@main.rs"], taken);
        list.Move(1);
        list.Accept();
        Assert.Equal(["@main.rs", "@mail.rs"], taken);

        // Elsewhere in the same words it is for nothing, and neither is it once the word is over.
        list.Stand(new("看@ma，谢谢", 0));
        Assert.Empty(list.Rows);
        list.Stand(new("看@ma，谢谢", 4));
        Assert.Equal(2, list.Rows.Count);
        Write("看@ma ，谢谢", 5);
        Assert.Empty(list.Rows);
        Write("", 0);
        Assert.Empty(list.Rows);
    }

    /// <summary>Enter on a list of a letter ago: where there is nothing to take now, or nobody says, it does what it does without a list. Tab does nothing.</summary>
    [Fact]
    public void Enter_is_not_lost_where_nothing_is_offered_any_more()
    {
        var (taken, sent) = (0, 0);
        SuggestionList Waiting()
        {
            var list = new SuggestionList(_ => taken++);
            list.Stand(new("看@m", 3));
            list.For("看@m");
            list.Take(Files("看@m", "", "a.md"));
            list.Stand(new("看@ma", 4));
            list.For("看@ma");
            return list;
        }
        var list = Waiting();
        list.Accept(() => sent++);
        list.Take(Files("看@ma", ""));
        Assert.Equal((0, 1), (taken, sent));
        list = Waiting();
        list.Accept(() => sent++);
        list.Unsaid("看@m");
        Assert.Equal((1, 1), (sent, list.Rows.Count));
        list.Unsaid("看@ma");
        Assert.Equal((2, 0), (sent, list.Rows.Count));

        list = Waiting();
        list.Accept();
        list.Take(Files("看@ma", ""));
        // Closed or written on, the key was for what stood there.
        list = Waiting();
        list.Accept(() => sent++);
        list.Close();
        list.Take(Files("看@ma", ""));
        list = Waiting();
        list.Accept(() => sent++);
        list.Stand(new("看@mai", 5));
        list.For("看@mai");
        list.Take(Files("看@mai", "", "mail.rs"));
        Assert.Equal((0, 2), (taken, sent));
    }

    [Fact]
    public void A_list_the_service_no_longer_answers_for_is_let_go() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        var (chat, sent) = (model.Lead, 0);
        service.Says(Path + "/suggest", Commands);
        chat.Draft = "/";
        await OneThread.Until(() => chat.Suggestions.Rows.Count == 2, "the commands");
        service.Says(Path + "/suggest", "{}", HttpStatusCode.InternalServerError);
        chat.Draft = "/r";
        chat.Suggestions.Accept(() => sent++);
        await OneThread.Until(() => chat.Suggestions.Rows.Count == 0, "the list to go");
        Assert.Equal(("/r", 1), (chat.Draft, sent));
        model.Close();
    });

    [Fact]
    public void A_file_taken_in_the_middle_leaves_what_follows_and_the_caret_after_it() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        var (chat, asked) = (model.Lead, "");
        service.Answers[Path + "/suggest"] = r =>
        {
            asked = Uri.UnescapeDataString(r.RequestUri!.Query);
            return (HttpStatusCode.OK, """{"rows":[{"label":"@a.md","detail":"","completion":"看@a.md ，谢谢","caret":7}]}""");
        };
        chat.Suggestions.Stand(new("看@a，谢谢", 3));
        chat.Draft = "看@a，谢谢";
        await OneThread.Until(() => chat.Suggestions.Rows.Count == 1, "the file");
        Assert.Contains("draft=看@a&after=，谢谢", asked, StringComparison.Ordinal);
        chat.Suggestions.Accept();
        Assert.Equal(("看@a.md ，谢谢", 7), (chat.Draft, chat.Suggestions.At(chat.Draft)));
        model.Close();
    });

    /// <summary>Written faster than it is offered, a command is still asked about before it goes.</summary>
    [Fact]
    public void A_command_that_is_none_does_not_go_and_one_of_Januss_own_is_shown() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        var chat = model.Lead;
        service.Says(Path + "/actions", "{}");
        service.Says(Path + "/suggest", """{"rows":[],"blocked":"没有这个命令"}""");
        chat.Draft = "/nope";
        await model.Send(chat);
        Assert.Equal(("/nope", "没有这个命令"), (chat.Draft, chat.Suggestions.Now?.Blocked));

        service.Says(Path + "/suggest", """{"rows":[],"janus":"skills"}""");
        chat.Draft = "/janus:skills";
        await model.Send(chat);
        Assert.Equal(("", JanusCommand.Skills), (chat.Draft, chat.Asked!.Value));
        Assert.Equal(0, service.Count($"POST {Path}/actions"));

        service.Says(Path + "/suggest", """{"rows":[]}""");
        chat.Draft = "/review a.txt";
        await model.Send(chat);
        Assert.Equal(1, service.Count($"POST {Path}/actions"));
        model.Close();
    });

    [Fact]
    public void The_newest_message_is_taken_back_before_what_was_written_meanwhile() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Says(Path + "/view", """{"seq":2,"live":true,"sessions":{"member:lead":{"mode":{"enabled":true},"rows":[],"retract":{"id":"m1","text":"写错了","images":["images/a.png"]}}}}""");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        var chat = model.Lead;
        chat.Draft = "别的";
        Assert.False(model.TakeBack(chat));
        chat.Draft = "";

        service.Says(Path + "/actions", """{"message":"不行"}""", HttpStatusCode.BadRequest);
        // Its picture cannot be had: it would be lost, so the message stays where it is.
        Assert.True(model.TakeBack(chat));
        await OneThread.Until(() => model.Root.Toast is not null, "why not");
        Assert.Equal(("这条消息的图片读不出来，它还在原处", 0), (model.Root.Toast, service.Count($"POST {Path}/actions")));

        service.Says(Path + "/image", "GIF89a");
        Assert.True(model.TakeBack(chat));
        await OneThread.Until(() => model.Root.Problems.Count == 1, "the refusal");
        Assert.True(chat.Empty);

        service.Says(Path + "/actions", "{}");
        Assert.True(model.TakeBack(chat));
        chat.Draft = "先写了";
        await OneThread.Until(() => chat.Draft != "先写了", "the message");
        Assert.Equal("写错了\n先写了", chat.Draft);
        var sent = service.Sent.Last(s => s.Path == Path + "/actions").Body;
        Assert.Equal(("retract", "m1", "lead"), (sent["type"].Str, sent["id"].Str, sent["member"].Str));
        Assert.Equal(["1.png"], chat.Images.Select(i => i.Name));
        model.Close();
    });

    /// <summary>A message that waits is asked for once, leaves the list at once and comes back before what was written; one that went in meanwhile stays, and the service says why.</summary>
    [Fact]
    public void A_message_that_waits_is_changed_dropped_or_sent_now() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Says(Path + "/view", """
            {"seq":2,"live":true,"sessions":{"member:lead":{"mode":{"enabled":true},"rows":[],"pending":[
              {"id":"m1","text":"第一条","label":"排队 · 这一轮结束后发送","delivery":"queued","tone":"amber","images":["images/a.png"],"acts":[
                {"act":"sendNow","label":"立即发送","help":"插进这一轮"},{"act":"edit","label":"编辑","help":"放回输入框"},{"act":"delete","label":"删除","help":"不发了"},{"act":"later","label":"以后","help":""}]},
              {"id":"m2","text":"第二条","label":"排队 · 这一轮结束后发送","delivery":"queued","tone":"amber","images":[],"acts":[]}]}}}
            """);
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        var chat = model.Lead;
        var first = chat.OnTheirWay[0];
        Assert.Equal([WaitingAct.SendNow, WaitingAct.Edit, WaitingAct.Delete], first.Acts.Select(a => a.Act));
        Assert.Equal(["images/a.png"], first.Images);
        Assert.Empty(chat.OnTheirWay[1].Acts);

        // What of it would be lost in the composer keeps it in the queue, where it can be asked for again.
        await model.Do(chat, first, WaitingAct.Edit);
        Assert.Equal("这条消息的图片读不出来，它还在原处", model.Root.Toast);
        service.Says(Path + "/image", "GIF89a");
        chat.Images = [.. Enumerable.Repeat(Attachment.Of("GIF89a"u8.ToArray(), "x.gif")!, Attachment.Most)];
        await model.Do(chat, first, WaitingAct.Edit);
        Assert.Equal("输入框里最多放 10 张图片，先去掉几张", model.Root.Toast);
        Assert.Equal((0, 2, false, Attachment.Most), (service.Count($"POST {Path}/actions"), chat.OnTheirWay.Count, chat.Changing(first), chat.Images.Count));
        chat.Images = [];

        service.Says(Path + "/actions", """{"message":"这条消息已经送出去了，改不了"}""", HttpStatusCode.Conflict);
        await model.Do(chat, first, WaitingAct.Edit);
        Assert.Equal((1, 2, true), (model.Root.Problems.Count, chat.OnTheirWay.Count, chat.Empty));
        Assert.False(chat.Changing(first));

        service.Says(Path + "/actions", "{}");
        chat.Draft = "先写了";
        var before = service.Sent.Count(s => s.Path == Path + "/actions");
        await Task.WhenAll(model.Do(chat, first, WaitingAct.Edit), model.Do(chat, first, WaitingAct.Edit));
        var sent = service.Sent.Where(s => s.Path == Path + "/actions").Skip(before).Select(s => s.Body).ToList();
        Assert.Equal(("unsend", "m1", "lead"), (Assert.Single(sent)["type"].Str, sent[0]["id"].Str, sent[0]["member"].Str));
        Assert.Equal(("第一条\n先写了", 1, 1), (chat.Draft, chat.Called, chat.Images.Count));
        Assert.Equal(["第二条"], chat.OnTheirWay.Select(p => p.Text));

        await model.Do(chat, chat.OnTheirWay[0], WaitingAct.SendNow);
        Assert.Equal("sendNow", service.Sent.Last(s => s.Path == Path + "/actions").Body["type"].Str);
        // It goes once the service shows that it went in.
        Assert.True(chat.Changing(Assert.Single(chat.OnTheirWay)));
        model.Close();
    });

    /// <summary>A reply says when it was said and is copied whole, also while only its opening shows.</summary>
    [Fact]
    public void A_reply_is_copied_whole() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Says(Path + "/view", """
            {"seq":2,"live":true,"events":[{"seq":1,"type":"member.message","data":{"text":"开头。"}},{"seq":2,"type":"member.message","data":{"text":"后面的全部。"}}],
             "sessions":{"member:lead":{"mode":{"enabled":true},"events":[1,2],"saidAt":{"1":"今天 18:03"},"rows":[{"kind":"text","id":1,"events":[1,2],"reply":true,"turn":1,"fold":false,"open":false,"summary":"开头。","gap":"block"}]}}}
            """);
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        var reply = Assert.IsType<Row.Text>(Assert.Single(model.Lead.Rows));
        Assert.Equal(("开头。", new Row.Told("今天 18:03", "开头。后面的全部。")), (reply.Words, reply.Spoken));
        model.Close();
    });

    /// <summary>What a new message did is read after the scrolling: laid out under the pointer it is a stutter.</summary>
    [Fact]
    public void Nothing_is_read_while_the_person_scrolls() => OneThread.Run(async () =>
    {
        var service = Service(1);
        var model = Open(service, out _);
        await OneThread.Until(() => service.Streams.Count == 1, "the stream");
        var before = service.Count($"GET {Path}/view");
        model.Scrolling = true;
        await service.Streams[0].Write("""data: {"seq":2}""" + "\n\n");
        await Task.Delay(60);
        Assert.Equal(before, service.Count($"GET {Path}/view"));
        model.Scrolling = false;
        await OneThread.Until(() => service.Count($"GET {Path}/view") > before, "the read");
        model.Close();
    });

    [Fact]
    public void A_loose_chat_knows_its_project_once_it_is_moved_into_one() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => service.Streams.Count == 1, "the stream");
        Assert.Null(model.Project);
        service.Says(Path + "/actions", "{}");
        Assert.True(await model.MoveTo(new(Json.Parse("""{"id":"p1","name":"账本"}"""))));
        Assert.Equal(("project", "p1"), (service.Sent[^1].Body["type"].Str, service.Sent[^1].Body["project"].Str));
        service.Says(Path, """{"run":{"snapshot":{"project":{"id":"p1","name":"账本"}}},"seq":3,"live":true}""");
        await service.Streams[0].Write("""data: {"seq":3,"type":"run.in_project"}""" + "\n\n");
        await OneThread.Until(() => model.Project is not null, "the project");
        Assert.Equal(("p1", "账本"), model.Project);
        model.Close();
    });

    [Fact]
    public void One_who_joined_a_task_is_called_by_their_name() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => service.Streams.Count == 1, "the stream");
        Assert.Equal("qin", model.Who("qin").Name);
        service.Says(Path, """{"run":{"snapshot":{"members":[{"id":"qin","name":"秦越","employee":"e9"}]}},"seq":3,"live":true}""");
        var told = false;
        model.Changed += what => told |= what == nameof(RecordModel.View) && model.Who("qin").Name == "秦越";
        await service.Streams[0].Write("""data: {"seq":3,"type":"run.crew_changed"}""" + "\n\n");
        await OneThread.Until(() => told, "their name");
        model.Close();
    });

    [Fact]
    public void The_delivery_is_copied_and_goes_to_the_branch_picked() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Says(Path + "/view", """
            {"seq":2,"live":true,"page":{"summary":"做好了","git":{"targets":[{"label":"main","chosen":true,"body":{"type":"merge_target","branch":"main"}},{"label":"dev","chosen":false,"body":{"type":"merge_target","branch":"dev"}}]}}}
            """);
        service.Says(Path + "/actions", "{}");
        var model = Open(service, out var root);
        await OneThread.Until(() => model.Loaded, "the task");
        model.CopySummary();
        Assert.Equal(("做好了", "已复制交付摘要"), (service.Effects.Copied, root.Toast));
        await model.MergeInto(model.View.MergeTargets[0]);
        Assert.DoesNotContain(service.Sent, s => s.Path == Path + "/actions");
        await model.MergeInto(model.View.MergeTargets[1]);
        Assert.Equal(("merge_target", "dev"), (service.Sent[^1].Body["type"].Str, service.Sent[^1].Body["branch"].Str));
        model.Close();
    });

    [Fact]
    public void A_session_says_its_plan_and_how_full_it_is()
    {
        var session = new SessionView(Json.Parse("""
            {"plan":[{"content":"看","status":"completed","over":true},{"content":"改","status":"in_progress"},{"content":"测","status":"pending"},{"content":"发","status":"来自以后"}],"planLeft":true,
             "usage":{"percent":26,"meter":"26% · 52K / 200K","tone":"amber","labels":"上下文 26%","help":"说明"}}
            """));
        Assert.Equal([PlanStep.States.Completed, PlanStep.States.InProgress, PlanStep.States.Pending, PlanStep.States.Pending], session.Plan.Select(s => s.State));
        Assert.Equal((true, true, false), (session.PlanLeft, session.Plan[0].Over, session.Plan[1].Over));
        Assert.Equal(new(26, "26% · 52K / 200K", "上下文 26%", "说明", Tone.Amber), session.Context);
        Assert.Null(new SessionView(Json.Parse("""{"plan":[]}""")).Context);
    }

    [Fact]
    public void A_session_says_what_runs_in_the_background()
    {
        var session = new SessionView(Json.Parse("""
            {"background":{"title":"2 个命令在后台运行","commands":[{"id":"b1","command":"npm run dev","since":1000,"canStop":true},{"id":"b2","command":"tail -f a","since":2000,"canStop":false}]}}
            """));
        Assert.Equal(new("2 个命令在后台运行", [new("b1", "npm run dev", 1000, true), new("b2", "tail -f a", 2000, false)]), session.Background);
        Assert.Null(new SessionView(Json.Parse("""{"background":null}""")).Background);
        Assert.Equal("ready", LivePreview.Of(Json.Parse("""{"text":"","background":{"b1":"ready"}}"""))?.Background["b1"].Str);
    }

    [Fact]
    public void One_command_in_the_background_is_stopped_by_its_id() => OneThread.Run(async () =>
    {
        var (service, _) = Busy();
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        Assert.True(await model.StopBackground(model.Lead, "b1"));
        var sent = service.Done.Last(s => s.Path == Path + "/actions").Body;
        Assert.Equal(("stopBackground", "b1", "lead"), (sent["type"].Str, sent["id"].Str, sent["member"].Str));
        model.Close();
    });

    [Fact]
    public void A_proposal_says_who_and_what_became_of_them()
    {
        var line = Assert.IsType<Line.Proposal>(Line.Of(Json.Parse("""
            {"kind":"proposal","proposal":7,"title":"提议了 2 位数字员工","status":"","state":"open","employees":[{"n":"1","name":"文案","duty":"写文案","hue":"grey","lead":true},{"n":"2","name":"林舟","change":true}]}
            """)));
        Assert.Equal((7, Line.Proposal.States.Open, "文案", true, false, true), (line.Number, line.State, line.Employees[0].Person.Name, line.Employees[0].Lead, line.Employees[0].Change, line.Employees[1].Change));
        // One of a state this app does not know offers nothing to save.
        Assert.Equal(Line.Proposal.States.Replaced, Assert.IsType<Line.Proposal>(Line.Of(Json.Parse("""{"kind":"proposal","state":"来自以后"}"""))).State);
    }

    /// <summary>Two at the same work are one line of the team; one who was moved to another Agent is who they were; who left is not on it.</summary>
    [Fact]
    public void Who_is_on_it_is_a_team_to_change() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Says(Path, """
            {"run":{"snapshot":{"members":[{"id":"m1","agent":"spare","ownAgent":"codex","name":"Codex","duty":"查账"},{"id":"m2","agent":"codex","name":"Codex"},
              {"id":"gone","employee":"li","name":"小李"},{"id":"lead","employee":"zhou","name":"小周","lead":true}]}},"seq":2,"live":true}
            """);
        service.Says(Path + "/view", """{"seq":2,"live":true,"run":{"kind":"goal"},"members":[{"id":"gone","left":true},{"id":"m1"}]}""");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the task");
        Assert.Equal(["小周", "Codex", "Codex"], model.People.Select(p => p.Name));
        var (zhou, codex) = (new One(One.Kind.Employee, "zhou"), new One(One.Kind.Agent, "codex"));
        Assert.Equal(new Crew(zhou, [new(zhou), new(codex, 2, "查账")]), model.CrewNow);
        model.Close();
    });

    [Fact]
    public void A_chat_others_join_goes_on_as_a_task_with_what_was_being_written() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        service.Says("/api/runs/s1", """{"run":{},"seq":3,"live":true}""");
        service.Says("/api/runs/s1/view", View(3, true, "你好"));
        var root = service.Store();
        var records = new RecordStore(root);
        root.Open(new Screen.Record("s1", Owner.Solo));
        root.Open(new Screen.Inbox());
        root.Open(new Screen.Record("s1", Owner.Solo));
        await OneThread.Until(() => records.Shown!.Loaded, "the chat");
        records.Shown!.Lead.Draft = "还没发的";
        var (asked, form) = (new AskCard(Json.Parse("""{"kind":"question","key":"q"}""")), new AskCard(Json.Parse("""{"kind":"form","key":"f"}""")));
        records.Shown.Asks.Note(asked, "写了一半");
        records.Shown.Asks.Value(form, "name", "名字");
        service.Says(Path + "/actions", """{"message":"先放进项目"}""", HttpStatusCode.BadRequest);
        Assert.False(await records.Shown.Bring(Crew.Empty));
        Assert.Equal(new Screen.Record("s1", Owner.Solo), root.Screen);

        service.Says(Path + "/actions", """{"ok":true,"owner":"run"}""");
        Assert.True(await records.Shown.Bring(Crew.Empty));
        var task = new Screen.Record("s1", Owner.Run);
        Assert.Equal((task, "还没发的"), (root.Screen, records.Shown.Lead.Draft));
        Assert.Equal(("写了一半", "名字"), (records.Shown.Asks.Note(asked), records.Shown.Asks.Value(form, "name").Str));
        Assert.Equal([task, new Screen.Inbox()], root.BackStack);
        await OneThread.Until(() => records.Shown.Loaded, "the task");
        records.Close();
    });

    [Fact]
    public void All_the_work_is_asked_for_once_the_person_wants_it() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var asked = new List<string>();
        service.Answers[Path + "/view"] = r =>
        {
            asked.Add(r.RequestUri!.Query);
            return (HttpStatusCode.OK, View(2, true, "你好"));
        };
        var root = service.Store();
        var records = new RecordStore(root);
        root.Open(new Screen.Record("s1", Owner.Solo));
        await OneThread.Until(() => asked.Count > 0, "the chat");
        Assert.DoesNotContain("detail=1", asked[0], StringComparison.Ordinal);
        root.WholeProcess = true;
        await OneThread.Until(() => asked[^1].Contains("detail=1", StringComparison.Ordinal), "all the work");
        Assert.True(service.Store(root.Services.Defaults).WholeProcess);
        Assert.False(service.Store().WholeProcess);
        records.Close();
    });

    [Fact]
    public void The_log_is_saved_where_the_person_says_and_nowhere_when_they_do_not() => OneThread.Run(async () =>
    {
        using var folder = new Scratch();
        var service = Service(2, "你好");
        var model = Open(service, out var root);
        await OneThread.Until(() => model.Loaded, "the chat");
        service.Says(Path + "/export", """{"seq":1}""");
        await model.Export();
        Assert.Equal(0, service.Count($"GET {Path}/export"));
        service.Effects.SaveIn = folder.Path;
        await model.Export();
        Assert.Equal("""{"seq":1}""", File.ReadAllText(System.IO.Path.Combine(folder.Path, "janus-s1.jsonl")));
        service.Says(Path + "/export", """{"message":"不行"}""", HttpStatusCode.BadRequest);
        await model.Export();
        Assert.Equal("不行", root.Problems.Single().Problem.Title);
        model.Close();
    });

    [Fact]
    public void What_cannot_be_done_says_why()
    {
        var view = new RecordView(Json.Parse("""{"actions":{"project":{"ok":false,"why":"等这一轮结束"},"delete":{"ok":true}},"page":{"git":{"targets":[{"label":"main","chosen":true,"body":{"type":"merge_target"}}]}}}"""));
        Assert.Equal((new(false, "等这一轮结束"), new(true, ""), new Allowed(false, "")), (view.May("project"), view.May("delete"), view.May("来自以后")));
        Assert.Equal(("main", "merge_target", null), (view.MergeTargets[0].Label, view.MergeTargets[0].Action["type"].Str, view.Summary));
    }

    private static readonly SessionTarget Part = new(SessionTarget.Kind.Subtask, "t1");

    /// <summary>What the service has of <see cref="Part"/> at event <paramref name="seq"/>.</summary>
    private static string PartView(int seq, params string[] replies) => View(seq, true, replies).Replace("member:lead", Part.Key, StringComparison.Ordinal);

    [Fact]
    public void A_conversation_beside_the_leads_has_its_own_rows_words_and_draft() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var (ofPart, ofLead) = (new List<string>(), new List<string>());
        service.Answers[Path + "/view"] = asked =>
        {
            var query = Uri.UnescapeDataString(asked.RequestUri!.Query);
            var part = query.Contains($"session={Part.Key}&", StringComparison.Ordinal);
            (part ? ofPart : ofLead).Add(query);
            return (HttpStatusCode.OK, part ? PartView(2, "改好了", "也测了") : View(2, true, "你好"));
        };
        var model = Open(service, out _);
        await OneThread.Until(() => service.Streams.Count == 1, "the stream");
        Assert.Empty(ofPart);
        // Its agent wrote before anyone looked.
        await service.Streams[0].Say("live", """{"seq":2,"previews":{"subtask:t1":{"text":"接着测"},"member:lead":{"text":"我看看"}}}""");
        await OneThread.Until(() => model.Lead.Preview is not null, "the lead's preview");

        model.ShowBeside(Part);
        var beside = model.Beside!;
        Assert.False(beside.Loaded);
        await OneThread.Until(() => beside.Loaded, "the subtask's rows");
        Assert.Equal((2, 1), (beside.Rows.Count, model.Lead.Rows.Count));
        Assert.Equal(("接着测", "我看看"), (beside.Preview?.Text, model.Lead.Preview?.Text));

        // A row opened in one is asked for in that one only.
        model.Set(beside, 3, true);
        await OneThread.Until(() => ofPart.Any(r => r.Contains("open=3", StringComparison.Ordinal)), "the opened row");
        Assert.DoesNotContain(ofLead, r => r.Contains("open=", StringComparison.Ordinal));

        beside.Draft = "先别合并";
        model.ShowBeside(null);
        Assert.Equal([model.Lead], model.Shown);
        var (read, leads) = (ofPart.Count, ofLead.Count);
        await service.Streams[0].Write("""data: {"seq":3}""" + "\n\n");
        await OneThread.Until(() => ofLead.Count > leads, "the read of the lead's");
        Assert.Equal(read, ofPart.Count);

        model.ShowBeside(new(SessionTarget.Kind.Subtask, "t1"));
        Assert.Same(beside, model.Beside);
        Assert.Equal(("先别合并", ""), (model.Beside!.Draft, model.Lead.Draft));
        await OneThread.Until(() => ofPart.Count > read, "the read when it is opened again");
        model.Close();
    });

    /// <summary>The server puts the steps of a subtask only into the view that is asked for its conversation.</summary>
    [Fact]
    public void What_happened_to_a_subtask_comes_with_its_own_conversation()
    {
        var asked = new RecordView(Json.Parse("""{"seq":1,"page":{"subtasks":{"T1":{"trace":[{"seq":1,"text":"派出"},{"seq":2,"text":"开始"}]},"T2":{"trace":[{"seq":3,"text":"别的"}]}}}}"""));
        var talk = new Conversation(new(SessionTarget.Kind.Subtask, "T1"));
        Assert.Empty(talk.Trace);
        talk.Take(asked);
        Assert.Equal(["派出", "开始"], talk.Trace.Select(t => t.Text));
        var lead = new Conversation(SessionTarget.Lead);
        lead.Take(asked);
        Assert.Empty(lead.Trace);
    }

    /// <summary>The view had them a moment before the record said who they are, and is the same after.</summary>
    [Fact]
    public void Someone_who_joined_goes_by_their_name_on_a_page_drawn_before_that_was_known() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded && service.Streams.Count == 1, "the chat");
        var drawn = new List<string>();
        model.Changed += what => { if (what == nameof(RecordModel.View)) drawn.Add(model.Who("qin").Name); };
        await model.Reread();
        Assert.Empty(drawn);
        service.Says(Path, """{"run":{"snapshot":{"members":[{"id":"lead","name":"小周","employee":"zhou"},{"id":"qin","name":"秦越","employee":"qin"}]}},"seq":2,"live":true}""");
        await model.Reread();
        Assert.Equal(["秦越"], drawn);
        model.Close();
    });

    [Fact]
    public void A_subtasks_conversation_is_with_the_one_it_was_given_to() => OneThread.Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/runs/s1", """{"run":{"snapshot":{"members":[{"id":"lead","name":"林舟"},{"id":"han","name":"韩松"}]}},"seq":1,"live":true}""");
        service.Says("/api/runs/s1/view", """{"seq":1,"live":true,"subtasks":[{"id":"T1","member":"han"}]}""");
        var model = new RecordModel(service.Store(), "s1", Owner.Run);
        _ = model.Follow();
        await OneThread.Until(() => model.Loaded, "the task");
        Assert.Equal(["韩松", "林舟", "T9"], new SessionTarget[] { new(SessionTarget.Kind.Subtask, "T1"), SessionTarget.Lead, new(SessionTarget.Kind.Subtask, "T9") }.Select(t => model.With(t).Person.Name));
        model.Close();
    });

    [Fact]
    public void More_is_said_of_a_member_than_their_name_and_nothing_of_the_person() => OneThread.Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/runs/s1", """{"run":{"snapshot":{"members":[{"id":"lead","name":"林舟","lead":true},{"id":"han","name":"韩松","duty":"写后端"}]}},"seq":1,"live":true}""");
        service.Says("/api/runs/s1/view", """{"seq":1,"live":true,"members":[{"id":"han","setup":"Codex · 默认模型","version":"第 2 版"}]}""");
        var model = new RecordModel(service.Store(), "s1", Owner.Run);
        _ = model.Follow();
        await OneThread.Until(() => model.Loaded, "the task");
        Assert.Equal(["写后端", "Codex · 默认模型", "第 2 版"], model.Speaker("han").More);
        Assert.Equal((true, false, 0), (model.Speaker("lead").Leads, model.Speaker("han").Leads, model.Speaker("user").More.Count));
        model.Close();
        // The one of a chat or a Loop holds its session and leads nobody.
        service.Says("/api/solos/l1", """{"run":{"snapshot":{"members":[{"id":"lead","name":"项目主控","lead":true}]}},"seq":1,"live":true}""");
        service.Says("/api/solos/l1/view", """{"seq":1,"live":true,"run":{"kind":"loop"}}""");
        var loop = new RecordModel(service.Store(), "l1", Owner.Solo);
        _ = loop.Follow();
        await OneThread.Until(() => loop.Loaded, "the Loop");
        Assert.Equal(("项目主控", false), (loop.Speaker("lead").Person.Name, loop.Speaker("lead").Leads));
        loop.Close();
    });

    [Fact]
    public void The_leads_conversation_is_never_beside_itself() => OneThread.Run(async () =>
    {
        var model = Open(Service(2, "你好"), out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        model.ShowBeside(SessionTarget.Lead);
        Assert.Null(model.Beside);
        Assert.Same(model.Lead, model.Talk(SessionTarget.Lead));
        model.Close();
    });

    [Fact]
    public void Only_the_newest_rows_are_made_until_more_are_asked_for()
    {
        var chat = new Conversation(SessionTarget.Lead);
        chat.Take(new RecordView(Json.Parse(View(200, true, [.. Enumerable.Range(0, 150).Select(i => $"第 {i} 句")]))));
        Assert.Equal((150, 90), (chat.Rows.Count, chat.Start));
        chat.Hold();
        chat.Take(new RecordView(Json.Parse(View(210, true, [.. Enumerable.Range(0, 160).Select(i => $"第 {i} 句")]))));
        Assert.Equal(90, chat.Start);
        chat.Earlier();
        Assert.Equal(30, chat.Start);
        chat.Earlier();
        Assert.Equal(0, chat.Start);
        chat.Release();
        Assert.Equal(100, chat.Start);
    }

    /// <summary>A chat whose turn of a command and an edit goes on, and once it is over.</summary>
    private static RecordView Working(int seq, bool running) => new(Json.Parse($$$$"""
        {"seq":{{{{seq}}}},"live":true,"run":{"kind":"chat","status":"running"},
         "events":[{"seq":3,"type":"tool.call","data":{"callId":"c1"}},{"seq":4,"type":"member.message","data":{"text":"好了"}}],
         "sessions":{"member:lead":{"rows":[
           {"kind":"head","id":-9,"turn":1,"member":"lead","running":{{{{(running ? "true" : "false")}}}},"open":{{{{(running ? "true" : "false")}}}},"heading":{{{{(running ? "\"核对排序\"" : "null")}}}}},
           {"kind":"activity","id":-26,"events":[3],"open":true,"turn":1,"fold":true},
           {{{{(running ? "" : """{"kind":"text","id":4,"events":[4],"reply":true,"turn":1},""")}}}}
           {"kind":"edits","id":-11,"turn":1,"files":[{"path":"/w/a.py","changes":[]}],"whileFolded":{{{{(running ? "true" : "false")}}}}}]}}}
        """));

    private static string Kinds(Conversation chat) => string.Join(' ', chat.Rows.Select(r => r is Row.Head { Open: { } open } ? open ? "open" : "folded" : r.GetType().Name));

    [Fact]
    public void A_running_turn_is_open_and_its_card_is_for_when_it_is_folded()
    {
        var chat = new Conversation(SessionTarget.Lead);
        chat.Take(Working(3, running: true));
        Assert.Equal("open Activity", Kinds(chat));
        Assert.Equal("核对排序", chat.Rows.OfType<Row.Head>().Single().Heading);
        chat.Set(-9, false);
        Assert.Equal("folded Edits", Kinds(chat));
        chat.Take(Working(4, running: false));
        Assert.Equal("folded Text Edits", Kinds(chat));
    }

    /// <summary>A turn of 200 steps of which the view has the newest.</summary>
    [Fact]
    public void The_older_work_of_a_long_turn_is_one_row_and_what_is_read_stays()
    {
        var chat = new Conversation(SessionTarget.Lead);
        chat.Take(new RecordView(Json.Parse("""
            {"seq":9,"live":true,"run":{"kind":"chat","status":"running"},
             "events":[{"seq":3,"type":"tool.call","data":{"callId":"c1"}}],
             "sessions":{"member:lead":{"rows":[
               {"kind":"head","id":-9,"turn":1,"member":"lead","running":true,"open":true,"kept":-90},
               {"kind":"older","id":-13,"turn":1,"count":80,"from":-50,"fold":true},
               {"kind":"activity","id":-90,"events":[3],"open":true,"turn":1,"fold":true}]}}}
            """)));
        Assert.Equal("open Older Activity", Kinds(chat));
        var older = chat.Rows.OfType<Row.Older>().Single();
        Assert.Equal(80, older.Count);
        Assert.Empty(chat.From);
        chat.Hold();
        Assert.Equal([-90], chat.From);
        chat.Reach(older);
        Assert.Equal([-50, -90], chat.From);
        chat.Release();
        Assert.Empty(chat.From);
        chat.Set(-9, false);
        Assert.Equal("folded", Kinds(chat));
    }

    /// <summary>What they read would be gone under their eyes.</summary>
    [Fact]
    public void A_turn_that_is_over_folds_once_nobody_reads_further_up()
    {
        var chat = new Conversation(SessionTarget.Lead);
        chat.Take(Working(3, running: true));
        chat.Hold();
        Assert.Equal([-9], chat.Opened);
        chat.Take(Working(4, running: false));
        Assert.Equal("open Activity Text Edits", Kinds(chat));
        chat.Release();
        Assert.Equal("folded Text Edits", Kinds(chat));
        Assert.Empty(chat.Opened);

        // Begun while they were further up already; and what they folded themselves stays folded.
        chat.Hold();
        chat.Take(Working(5, running: true));
        chat.Take(Working(6, running: false));
        Assert.Equal("open Activity Text Edits", Kinds(chat));
        chat.Set(-9, false);
        Assert.Equal("folded Text Edits", Kinds(chat));
    }

    /// <summary>A turn that only says something has a line while it runs, and the newest reply is whole until there is a newer one: both stay while the person reads further up.</summary>
    [Fact]
    public void Neither_the_line_of_a_turn_nor_the_reply_being_read_goes_while_the_person_reads_further_up()
    {
        static RecordView At(int seq, bool running, bool newer) => new(Json.Parse($$$$"""
            {"seq":{{{{seq}}}},"live":true,"run":{"kind":"chat","status":"running"},
             "events":[{"seq":2,"type":"member.message","data":{"text":"很长的回复"}},{"seq":5,"type":"member.message","data":{"text":"下一条"}}],
             "sessions":{"member:lead":{"rows":[
               {"kind":"text","id":2,"events":[2],"reply":true,"turn":1,"open":{{{{(newer ? "false" : "null")}}}},"summary":"很长"},
               {"kind":"head","id":-9,"turn":2,"member":"lead","running":{{{{(running ? "true" : "false")}}}},"summary":"用了 3 秒"}{{{{(newer ? "," : "")}}}}
               {{{{(newer ? """{"kind":"text","id":5,"events":[5],"reply":true,"turn":2}""" : "")}}}}]}}}
            """));
        static string Said(Conversation chat) => string.Join('|', chat.Rows.OfType<Row.Text>().Select(t => t.Words));
        var chat = new Conversation(SessionTarget.Lead);
        chat.Take(At(4, running: true, newer: false));
        Assert.True(chat.Hold());
        // Already held: nothing else to read.
        Assert.False(chat.Hold());
        chat.Take(At(5, running: false, newer: true));
        Assert.Equal(("很长的回复|下一条", true), (Said(chat), chat.Holds(-9)));
        chat.Release();
        Assert.Equal(("很长|下一条", false), (Said(chat), chat.Holds(-9)));
    }

    [Fact]
    public void A_change_shows_its_beginning_with_the_number_of_each_line()
    {
        static CallDiff Edit(int lines, string text = "x", int rest = 0) => new("/w/a.py", lines, 0, [.. Enumerable.Range(1, lines).Select(i => new CallDiff.Line("+", text, i + 97))], rest);
        Assert.Equal([10, 6], CallDiff.Beginning([Edit(10), Edit(10), Edit(3)]).Select(d => d.Lines.Count));
        Assert.True(CallDiff.Cuts([Edit(17)]) && !CallDiff.Cuts([Edit(16)]));
        var wide = Edit(1, new string('x', 239) + "😀");
        Assert.True(CallDiff.Cuts([wide]));
        Assert.Equal(new string('x', 239) + "…", CallDiff.Beginning([wide])[0].Lines[0].Text);
        Assert.Equal([("+", " 98  +x\n 99  +x\n100  +x", [6, 14, 22])], Edit(3).Blocks());
        Assert.Equal([("+", " 98  +x", [6])], CallDiff.Aligned([Edit(1), Edit(3)])[0].Blocks());
        Assert.Equal(7, CallDiff.Of(Json.Parse("""{"path":"a","lines":[],"rest":7}""")).Rest);
    }

    /// <summary>What tells the person who reads further up that something came: only what is in this conversation, and nothing they opened.</summary>
    [Fact]
    public void The_newest_of_a_conversation_moves_only_with_what_is_in_it()
    {
        static RecordView At(int seq, string rows) => new(Json.Parse($$$$"""{"seq":{{{{seq}}}},"sessions":{"subtask:T1":{"rows":[{{{{rows}}}}]}}}"""));
        const string turn = """{"kind":"head","id":2,"turn":2,"open":false},{"kind":"activity","id":3,"turn":2,"fold":true,"events":[3,5],"open":false}""";
        var talk = new Conversation(new(SessionTarget.Kind.Subtask, "T1"));
        Assert.Equal(0, talk.Newest);
        talk.Take(At(6, turn));
        Assert.Equal(5, talk.Newest);
        talk.Set(2, open: true);
        talk.Take(At(40, turn));
        Assert.Equal(5, talk.Newest);
        // It is read before the lead's: the record's own number is no measure of it.
        talk.Take(At(41, turn + """,{"kind":"item","id":41,"seq":41}"""));
        Assert.Equal(41, talk.Newest);
    }

    private static string Asking(int seq, params string[] keys) => Json.Of(("seq", seq), ("live", true), ("run", Json.Of(("kind", "chat"), ("status", "running"))),
        ("cards", Json.List([Json.Of(("key", "elsewhere"), ("kind", "question")), .. keys.Select(k => Json.Of(("key", k), ("kind", "approval"), ("answerable", true),
            ("actions", Json.List([Json.Of(("label", "允许一次"), ("prominent", true), ("body", Json.Of(("allow", k)))), Json.Of(("label", "拒绝"), ("deny", true), ("body", Json.Of(("deny", k))))]))))])),
        ("sessions", Json.Of(("member:lead", Json.Of(("mode", Json.Of(("enabled", true))), ("requests", Json.List(keys.Select((k, i) => Json.Of(("key", k), ("row", i + 2)))))))))).ToString();

    [Fact]
    public void The_oldest_request_shows_until_another_is_turned_to()
    {
        var chat = new Conversation(SessionTarget.Lead);
        chat.Take(new RecordView(Json.Parse(Asking(3, "a", "b", "c"))));
        Assert.Equal(["a", "b", "c"], chat.Waiting.Select(w => w.Card.Key));
        Assert.Equal(0, chat.Showing);
        chat.Turn(1);
        // Another one came, and the oldest was answered: what the person reads stays.
        chat.Take(new RecordView(Json.Parse(Asking(4, "b", "c", "d"))));
        Assert.Equal("b", chat.Waiting[chat.Showing].Card.Key);
        chat.Take(new RecordView(Json.Parse(Asking(5, "c", "d"))));
        Assert.Equal("c", chat.Waiting[chat.Showing].Card.Key);
    }

    [Fact]
    public void An_approval_is_answered_from_the_keyboard_only_while_nothing_is_there_to_send() => OneThread.Run(async () =>
    {
        var service = Service(4);
        service.Says(Path + "/view", Asking(4, "a", "b"));
        service.Says(Path + "/actions", "{}");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Live, "the chat");
        model.Lead.Draft = "先";
        Assert.False(model.AnswerDocked(model.Lead, deny: true));
        model.Lead.Draft = "";
        // The same keys send a picture that stands there alone: that is no yes.
        model.Lead.Images = [Attachment.Of(Png, "图.png")!];
        Assert.False(model.AnswerDocked(model.Lead, deny: false));
        model.Lead.Images = [];
        Assert.Equal(0, service.Count("POST " + Path + "/actions"));
        model.Lead.Turn(1);
        Assert.True(model.AnswerDocked(model.Lead, deny: true));
        // Pressed again before the page shows what came of it: nothing more goes.
        Assert.False(model.AnswerDocked(model.Lead, deny: false));
        await OneThread.Until(() => service.Count("POST " + Path + "/actions") == 1, "the refusal");
        model.Close();
    });

    [Fact]
    public void A_row_asked_for_is_made_before_it_is_brought_into_view()
    {
        var chat = new Conversation(SessionTarget.Lead);
        chat.Take(new RecordView(Json.Parse(View(200, true, [.. Enumerable.Range(0, 150).Select(i => $"第 {i} 句")]))));
        chat.Show(12);
        Assert.Equal((10, (12, 1)), (chat.Start, chat.Jump));
        chat.Show(12);
        Assert.Equal((12, 2), chat.Jump);
        chat.Show(9999);
        Assert.Equal((12, 2), chat.Jump);
    }

    [Fact]
    public void A_folded_turn_leaves_out_its_work_until_it_is_opened()
    {
        var view = new RecordView(Json.Parse("""
            {"seq":4,"events":[{"seq":2,"type":"tool.started"},{"seq":3,"type":"member.message","data":{"text":"好了"}}],
             "lines":{"2":{"kind":"tool","verb":"运行","what":"ls","state":"done","took":"1 秒"},"3":{"kind":"来自以后"}},
             "sessions":{"member:lead":{"later":1,"rows":[
               {"kind":"head","id":1,"turn":1,"member":"lead","open":false,"summary":"运行 1 条命令","gap":"round"},
               {"kind":"activity","id":2,"turn":1,"fold":true,"events":[2],"open":null,"gap":"line"},
               {"kind":"来自以后","id":9},
               {"kind":"text","id":3,"turn":1,"fold":false,"events":[3],"reply":true,"gap":"来自以后"}]}}}
            """));
        var chat = new Conversation(SessionTarget.Lead);
        chat.Take(view);
        Assert.Equal([1, 3], chat.Rows.Select(r => r.Id));
        chat.Set(1, true);
        Assert.Equal([1, 2, 3], chat.Rows.Select(r => r.Id));
        Assert.Equal([1], chat.Opened);
        var call = Assert.IsType<Line.Tool>(((Row.Activity)chat.Rows[1]).Calls[0].Line);
        Assert.Equal(("运行 ls", "1 秒"), (call.Words, call.More));
        Assert.Equal(Gap.None, chat.Rows[2].Gap);
    }
}
