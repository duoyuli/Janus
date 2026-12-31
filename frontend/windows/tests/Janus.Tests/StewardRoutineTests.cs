using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>What the person asked the steward to write from then on: what the page of the briefs reads of it, its form, and what is asked of the server.</summary>
public sealed class StewardRoutineTests
{
    private const string At = "/api/steward";
    private static readonly string[] Acts = ["4/run", "4/delete", "3/resume", "5/agree"];
    private const string View = """
        {"setup":{"step":null},"briefRows":[
          {"kind":"daily","n":null,"name":"每日简报","line":"每天 09:00","on":true},
          {"kind":"proposal","n":5,"name":"日报","line":"等你同意","on":true},
          {"kind":"routine","n":3,"name":"周报","when":"每周五 17:00","line":"上次没写成 · 每周五 17:00","on":true,"failed":true,"canWrite":true,"note":{"text":"上次没写成","ok":false,"busy":false}},
          {"kind":"routine","n":4,"name":"登录","line":"正在写…","on":true,"note":{"text":"正在写…","ok":true,"busy":true}}],
         "routines":{"note":"怎么用","add":{"title":"想让它定期写什么？","note":"比如：","examples":["每周五写周报"]},"minutes":[15,20,30],"sources":[{"id":"s1","label":"GitHub"}],
         "list":[
          {"n":3,"name":"周报","when":"每周五 17:00","trigger":{"kind":"schedule","cron":"0 17 * * 5"},"shape":{"kind":"weekly","hour":17,"minute":0,"day":5},"look":"这周的改动","deliver":"周报","next":"下次：周五 17:00"},
          {"n":4,"name":"登录","when":"收进提到「登录」的内容时","trigger":{"kind":"items","sources":["s1","gone"],"words":["登录","sign in"]},"shape":null,"look":"提到登录的","deliver":"回复","next":null}],
         "proposals":[{"n":5,"name":"日报","changes":"改「周报」","replaces":3,"when":"每天 18:00","look":"今天的事","deliver":"日报","next":"下次：今天 18:00"}]},
         "messages":[{"id":"a1","kind":"routine","text":"草稿","parts":{"routine":4,"title":"登录","when":"今天 14:20"}},{"id":"a0","kind":"routine","text":"旧草稿","parts":{"routine":null,"title":"月报","when":"12月1日 20:00"}}],
         "activity":[{"day":"今天","rows":[{"id":"r1","line":"写了一份","action":"routine","routine":4,"target":"a1"},{"id":"r2","line":"写了一份","action":"routine","routine":4,"target":null},{"id":"r3","line":"改了一页","action":"undo","target":"r3"}]}]}
        """;

    private static async Task<(FakeService, StewardStore)> Opened()
    {
        var service = new FakeService();
        service.Says(At, View);
        var store = new StewardStore(service.Store());
        await store.Load();
        return (service, store);
    }

    [Fact]
    public void The_page_reads_what_the_server_says_of_them() => Run(async () =>
    {
        var (_, store) = await Opened();
        var view = store.View!.Routines;
        var (weekly, login) = (view.List[0], view.List[1]);
        Assert.Equal((RoutineTrigger.Schedule, "下次：周五 17:00", RoutineTrigger.Items, null), (weekly.Trigger, weekly.Next, login.Trigger, login.Next));
        Assert.Equal(("改「周报」", 3), (Assert.Single(view.Proposals).Changes, view.Proposals[0].Replaces));
        Assert.Equal(["每周五写周报"], view.Add.Examples);
        Assert.Equal([BriefKind.Daily, BriefKind.Proposal, BriefKind.Routine, BriefKind.Routine], store.View.BriefRows.Select(r => r.Kind));
        Assert.Equal((true, new BriefNote("上次没写成", false, false), new BriefNote("正在写…", true, true)), (store.View.BriefRows[2].Failed, store.View.BriefRows[2].Note, store.View.BriefRows[3].Note));
        // One deleted since has a name and nowhere to lead.
        Assert.Equal([(4, "登录", "今天 14:20"), (null, "月报", "12月1日 20:00")], store.View.Messages.Select(m => m.Routine!.Value));
        Assert.Equal([(4, "a1"), (4, null), null], store.View.Activity[0].Rows.Select(r => r.Routine));
    });

    [Fact]
    public void The_form_sends_what_it_opened_with() => Run(async () =>
    {
        var (_, store) = await Opened();
        foreach (var r in store.View!.Routines.List)
        {
            var draft = RoutineDraft.Of(r, ["s1", "gone"]);
            Assert.Null(draft.Missing);
            Assert.Equal(r.Json["trigger"], draft.Body["trigger"]);
            Assert.Equal((r.Name, r.Look, r.Deliver), (draft.Body["name"].Str, draft.Body["look"].Str, draft.Body["deliver"].Str));
        }
    });

    [Fact]
    public void One_by_items_needs_something_to_go_by() => Run(async () =>
    {
        var (_, store) = await Opened();
        // A source taken away is left out: there is no box to do it with.
        var draft = new RoutineEdit(store, store.View!.Routines.List[1]).Now;
        Assert.Equal(["s1"], draft.Sources);
        Assert.Equal(["登录", "密码"], (draft with { Words = " 登录，, 密码\n" }).Body["trigger"]["words"].Strings);
        var bare = draft.With("s1", false) with { Words = " ， " };
        Assert.Equal("先选信息源，或写几个关键词", bare.Missing);
        Assert.Null(bare.With("s1", true).Missing);
        Assert.Equal("先写写成什么样", (draft with { Deliver = " " }).Missing);
    });

    [Fact]
    public void One_whose_sources_are_gone_asks_for_another() => Run(async () =>
    {
        var (_, store) = await Opened();
        var draft = RoutineDraft.Of(store.View!.Routines.List[1], ["s2"]) with { Name = "登录问题" };
        Assert.Equal("原来选的信息源不在了，先重新选一个", draft.Missing);
        Assert.Null(draft.With("s2", true).Missing);
        Assert.Null((draft with { Trigger = RoutineTrigger.Schedule }).Missing);
    });

    [Fact]
    public void The_hint_says_that_the_source_is_gone_until_another_is_picked() => Run(async () =>
    {
        var (_, store) = await Opened();
        var draft = RoutineDraft.Of(store.View!.Routines.List[1], ["s2"]);
        const string gone = "原来选的信息源不在了，先重新选一个", usual = "管家归纳完新收进的内容后看一次，符合的一起处理。一个信息源都不选，就是任何信息源。";
        Assert.Equal(gone, draft.SourcesHint);
        Assert.Equal(usual, draft.With("s2", true).SourcesHint);
        Assert.Equal(gone, draft.With("s2", true).With("s2", false).SourcesHint);
        Assert.Equal(usual, RoutineDraft.Of(store.View.Routines.List[1], ["s1"]).SourcesHint);
    });

    [Fact]
    public void Deleting_one_asks_first_and_the_rest_is_done_at_once() => Run(async () =>
    {
        var (service, store) = await Opened();
        foreach (var path in Acts) service.Says($"{At}/routines/{path}", "{}");
        var view = store.View!.Routines;
        await store.Act(view.List[1], RoutineAct.Delete);
        Assert.Equal("删除「登录」？", service.Effects.Asked!.Title);
        Assert.DoesNotContain($"POST {At}/routines/4/delete", service.Asked);
        service.Effects.Yes = true;
        await store.Act(view.List[1], RoutineAct.Delete);
        await store.Act(view.List[1], RoutineAct.Run);
        Assert.True(await store.TurnBrief(store.View.BriefRows[2], true));
        await store.Act(view.Proposals[0], RoutineAct.Agree);
        foreach (var path in Acts) Assert.Contains($"POST {At}/routines/{path}", service.Asked);
    });

    private const string Two = """{"days":[{"id":"a1","day":"今天 14:20","weekday":"周四"},{"id":"a0","day":"12月27日","weekday":"周日"}],"draft":{"id":"a1","title":"今天 14:20 的「登录」","meta":"周四 14:20","text":"草稿"}}""";

    [Fact]
    public void The_one_that_shows_has_what_it_wrote_until_it_is_gone() => Run(async () =>
    {
        var (service, store) = await Opened();
        const string drafts = $"{At}/routines/4/drafts";
        var asked = new List<string>();
        service.Answers[drafts] = request =>
        {
            asked.Add(request.RequestUri!.Query.Contains("draft=a0", StringComparison.Ordinal) ? "a0" : request.RequestUri.Query.Contains("draft=", StringComparison.Ordinal) ? "?" : "newest");
            return (HttpStatusCode.OK, Two);
        };
        await store.ShowRoutine(4, "a0");
        Assert.Equal((StewardTab.Briefs, "登录", "草稿", 2), (store.Tab, store.BriefShown?.Name, store.Drafts.Value?.Draft?.Text, store.Drafts.Value?.Days.Count));
        // It is read again with the steward, the same day; picked in the list, its newest.
        await store.Heard([new StreamNotice.Thing(StreamNotice.Things.Steward)]);
        await store.ShowBrief(store.View!.BriefRows[3]);
        Assert.Equal(["a0", "a0", "newest"], asked);
        // Out of reach, what was read stays; gone, the daily brief shows.
        service.Gone = true;
        await store.ReadAll();
        Assert.NotNull(store.Drafts.Value);
        service.Gone = false;
        service.Says(At, """{"briefRows":[{"kind":"daily","n":null,"name":"每日简报"}]}""");
        await store.ReadAll();
        Assert.Equal((new BriefPage.Daily(), "每日简报", 3), (store.BriefPage, store.BriefShown?.Name, asked.Count));
    });

    [Fact]
    public void One_written_now_shows_whichever_was_picked_before() => Run(async () =>
    {
        var (service, store) = await Opened();
        var asked = new List<string>();
        service.Answers[$"{At}/routines/4/drafts"] = request =>
        {
            asked.Add(request.RequestUri!.Query);
            return (HttpStatusCode.OK, Two);
        };
        var routine = store.View!.Routines.List[1];
        await store.ShowRoutine(4, "a0");
        // Not taken, the picked one stays; so it does when another is written.
        service.Says($"{At}/routines/4/run", """{"message":"不行"}""", HttpStatusCode.BadRequest);
        await store.Act(routine, RoutineAct.Run);
        service.Says($"{At}/routines/3/run", "{}");
        await store.Act(store.View.Routines.List[0], RoutineAct.Run);
        Assert.All(asked, query => Assert.Contains("draft=a0", query, StringComparison.Ordinal));
        asked.Clear();
        service.Says($"{At}/routines/4/run", "{}");
        await store.Act(routine, RoutineAct.Run);
        await store.Heard([new StreamNotice.Thing(StreamNotice.Things.Steward)]);
        Assert.NotEmpty(asked);
        Assert.All(asked, query => Assert.DoesNotContain("draft=", query, StringComparison.Ordinal));
    });

    [Fact]
    public void An_answer_that_comes_late_is_not_shown_for_another() => Run(async () =>
    {
        var (service, store) = await Opened();
        service.Says($"{At}/routines/4/drafts", Two);
        service.Says($"{At}/routines/3/drafts", """{"days":[],"draft":null}""");
        var late = store.ShowRoutine(4);
        var next = store.ShowRoutine(3);
        await Task.WhenAll(late, next);
        Assert.Equal(("周报", 0), (store.BriefShown?.Name, store.Drafts.Value!.Days.Count));
    });

    [Fact]
    public void A_proposal_has_nothing_to_read_and_agreed_to_goes_on_with_what_it_changed() => Run(async () =>
    {
        var (service, store) = await Opened();
        service.Says($"{At}/routines/3/drafts", """{"days":[],"draft":null}""");
        await store.ShowBrief(store.View!.BriefRows[1]);
        Assert.Equal((BriefKind.Proposal, false), (store.BriefShown!.Kind, store.Drafts.Asked));
        var proposal = store.View.Routines.Proposals[0];
        service.Answers[$"{At}/routines/5/agree"] = _ =>
        {
            service.Says(At, View.Replace("""{"kind":"proposal","n":5,"name":"日报","line":"等你同意","on":true},""", "", StringComparison.Ordinal));
            return (HttpStatusCode.OK, "{}");
        };
        await store.Act(proposal, RoutineAct.Agree);
        Assert.Equal((new BriefPage.Asked(3), true), (store.BriefPage, store.Drafts.Value is { Draft: null }));
    });

    [Fact]
    public void The_form_stays_open_when_the_server_does_not_take_it() => Run(async () =>
    {
        var (service, store) = await Opened();
        var routine = store.View!.Routines.List[1];
        store.Edit(routine);
        var edit = Assert.IsType<RoutineSheet>(store.Root.Sheet).Edit;
        Assert.False(edit.Dirty);
        edit.Now = edit.Now with { Name = "登录问题" };
        Assert.True(edit.Dirty);
        service.Says($"{At}/routines/4", """{"message":"不行"}""", HttpStatusCode.BadRequest);
        await edit.Save();
        Assert.NotNull(store.Root.Sheet);
        service.Says($"{At}/routines/4", "{}");
        await edit.Save();
        Assert.Null(store.Root.Sheet);
        Assert.Equal("登录问题", service.Sent.Last(s => s.Path == $"{At}/routines/4").Body["name"].Str);
    });
}
