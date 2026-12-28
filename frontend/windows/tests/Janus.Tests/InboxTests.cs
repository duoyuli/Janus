using System.Net;
using Janus.Base;
using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

public sealed class InboxTests
{
    private const string Waiting = """
        {"pending":[{"key":"r1/q","run":"r1","owner":"solo","runTitle":"改价格","projectName":"官网","title":"用哪个方案？","text":"两个都行","sub":"等了 2 分钟","ts":5,"canWait":true,"tone":"red","kind":"question","actions":[]},
                    {"key":"r2/a","run":"r2","owner":"run","runTitle":"发布","title":"要运行命令","text":"rm x","kind":"approval","canWait":false}],
         "later":[],"byRun":{"r1":{"count":1,"people":[{"id":"zhou","name":"小周","hue":"blue"}]}}}
        """;

    [Fact]
    public void It_says_what_waits_and_opens_there_first() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/inbox", Waiting);
        var store = service.Store();
        await store.Boot();
        Assert.Equal(new Screen.Inbox(), store.Screen);
        Assert.Equal(2, store.Pending);
        var (first, second) = (store.Inbox.View.Pending[0], store.Inbox.View.Pending[1]);
        Assert.Equal((Owner.Solo, "两个都行\n等了 2 分钟", true, false), (first.Owner, first.Detail, first.CanWait, first.Command));
        Assert.Equal(["小周"], store.Inbox.View.People("r1").Select(p => p.Name));
        Assert.Equal((true, "", Tone.Amber), (second.Command, second.ProjectName, second.Tone));
        store.Close();
    });

    [Fact]
    public void Put_off_ignored_and_brought_back_are_marks_of_the_servers() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/inbox/marks", "{}");
        var store = service.Store();
        await store.Inbox.Snooze("r1/q", DateTimeOffset.FromUnixTimeMilliseconds(99));
        await store.Inbox.Ignore("r1/q");
        await store.Inbox.Wake("r1/q");
        Assert.Equal([Json.Of(("key", "r1/q"), ("snoozedUntil", 99)), Json.Of(("key", "r1/q"), ("ignored", true)), Json.Of(("key", "r1/q"))], service.Sent.Select(s => s.Body));
        Assert.Equal(3, service.Count("GET /api/inbox"));
        service.Says("/api/inbox/marks", """{"message":"已经不在收件箱里了"}""", HttpStatusCode.NotFound);
        await store.Inbox.Ignore("gone");
        Assert.Equal("已经不在收件箱里了", Assert.Single(store.Problems).Problem.Title);
        store.Close();
    });

    [Fact]
    public void A_delivery_looked_at_on_its_page_goes_and_what_still_waits_stays() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/inbox", """{"pending":[{"key":"r1/d","run":"r1","owner":"run","kind":"delivered"},{"key":"r1/q","run":"r1","owner":"run","kind":"question"},{"key":"r2/d","run":"r2","owner":"run","kind":"delivered"}]}""");
        service.Says("/api/runs/r1", """{"seq":1,"live":true,"run":{"snapshot":{}}}""");
        service.Says("/api/runs/r1/view", """{"seq":1,"live":true}""");
        service.Answers["/api/inbox/marks"] = _ =>
        {
            service.Says("/api/inbox", """{"pending":[{"key":"r1/q","run":"r1","owner":"run","kind":"question"},{"key":"r2/d","run":"r2","owner":"run","kind":"delivered"}]}""");
            return (HttpStatusCode.OK, "{}");
        };
        var store = service.Store();
        var records = new RecordStore(store);
        await store.Inbox.Refresh();
        store.Open(new Screen.Record("r1", Owner.Run));
        await Until(() => records.Shown!.Loaded, "the task");
        // Behind another window, and under the settings, nothing is seen.
        store.OpenSettings();
        store.InFront = true;
        await Task.Delay(50);
        Assert.Empty(service.Sent);
        store.GoBack();
        await Until(() => store.Pending == 2, "the delivery to go");
        Assert.Equal(("/api/inbox/marks", Json.Of(("key", "r1/d"), ("ignored", true))), Assert.Single(service.Sent));
        records.Close();
        store.Close();
    });

    [Fact]
    public void A_delivery_that_went_meanwhile_is_nothing_to_tell_and_not_asked_for_ever() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/inbox", """{"pending":[{"key":"r1/d","run":"r1","owner":"run","kind":"delivered"}]}""");
        service.Says("/api/runs/r1", """{"seq":1,"live":true,"run":{"snapshot":{}}}""");
        service.Says("/api/runs/r1/view", """{"seq":1,"live":true}""");
        service.Says("/api/inbox/marks", """{"message":"已经不在收件箱里了"}""", HttpStatusCode.NotFound);
        var store = service.Store();
        var records = new RecordStore(store);
        store.InFront = true;
        await store.Inbox.Refresh();
        store.Open(new Screen.Record("r1", Owner.Run));
        await Until(() => service.Sent.Count == 1, "the mark");
        await Task.Delay(100);
        Assert.Single(service.Sent);
        Assert.Empty(store.Problems);
        records.Close();
        store.Close();
    });

    [Fact]
    public void One_put_off_comes_back_at_its_time() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/inbox", $$"""{"pending":[],"nextWake":{{Format.NowMs()}}}""");
        var store = service.Store();
        await store.Inbox.Refresh();
        service.Says("/api/inbox", Waiting);
        await Until(() => store.Pending == 2, "what was put off");
        store.Close();
    });

    [Fact]
    public void The_lists_read_again_are_counted_for_the_pages_with_their_own() => Run(async () =>
    {
        var store = new FakeService().Store();
        await store.LoadSidebar();
        await store.LoadSidebar();
        Assert.Equal(2, store.ListsReads);
        store.Close();
    });

    [Fact]
    public void An_answer_goes_once_to_its_record_and_what_the_server_says_of_it_shows() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/inbox", """
            {"pending":[{"key":"r1/q","run":"r1","owner":"solo","actions":[{"label":"允许","body":{"type":"approve","id":"q"}},{"label":"以后都允许","disabled":true,"help":"这次不行","body":{"type":"always"}}]}]}
            """);
        service.Says("/api/solos/r1/actions", """{"note":"管家已经回答了"}""");
        var store = service.Store();
        await store.Inbox.Refresh();
        var entry = store.Inbox.View.Pending[0];
        await store.Inbox.Act(entry, entry.Actions[1]);
        Assert.Empty(service.Sent);
        service.Says("/api/inbox", """{"pending":[]}""");
        var (one, again) = (store.Inbox.Act(entry, entry.Actions[0]), store.Inbox.Act(entry, entry.Actions[0]));
        Assert.Equal(["r1/q"], store.Inbox.Answering);
        await Task.WhenAll(one, again);
        var (path, body) = Assert.Single(service.Sent);
        Assert.Equal(("/api/solos/r1/actions", "approve", "q"), (path, body["type"].Str, body["id"].Str));
        Assert.NotEmpty(body["commandId"].Str);
        Assert.Equal((0, "管家已经回答了"), (store.Pending, store.Toast));
        Assert.Empty(store.Inbox.Answering);
        store.Close();
    });

    [Fact]
    public void An_answer_that_was_refused_leaves_the_entry_to_be_answered_again() => Run(async () =>
    {
        var service = new FakeService();
        service.Says("/api/inbox", """{"pending":[{"key":"r2/a","run":"r2","owner":"run","actions":[{"label":"允许","body":{"type":"approve"}}]}]}""");
        service.Says("/api/runs/r2/actions", """{"message":"现在不能回答"}""", HttpStatusCode.Conflict);
        var store = service.Store();
        await store.Inbox.Refresh();
        await store.Inbox.Act(store.Inbox.View.Pending[0], store.Inbox.View.Pending[0].Actions[0]);
        Assert.Equal((1, 0), (store.Pending, store.Inbox.Answering.Count));
        Assert.Equal("现在不能回答", Assert.Single(store.Problems).Problem.Title);
        store.Close();
    });
}
