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

    [Fact]
    public void A_message_is_sent_once_more_on_what_the_record_is_now() => OneThread.Run(async () =>
    {
        var service = Service(2, "你好");
        var model = Open(service, out _);
        await OneThread.Until(() => model.Loaded, "the chat");
        var refused = 0;
        service.Answers[Path + "/actions"] = _ =>
        {
            if (refused++ > 0) return (HttpStatusCode.OK, "{}");
            service.Says(Path, """{"run":{},"seq":7,"live":true}""");
            return (HttpStatusCode.Conflict, """{"message":"变了"}""");
        };
        model.Lead.Draft = "再说一句";
        await model.Send(model.Lead);
        var sent = service.Sent.Where(s => s.Path == Path + "/actions").Select(s => s.Body).ToList();
        Assert.Equal([2, 7], sent.Select(b => b["expectedSequence"].Int));
        Assert.Single(sent.Select(b => b["commandId"].Str).Distinct());
        Assert.Equal(("message", "lead", "再说一句"), (sent[1]["type"].Str, sent[1]["member"].Str, sent[1]["text"].Str));
        Assert.Equal(("", 1), (model.Lead.Draft, model.Lead.Sent));
        model.Close();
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
