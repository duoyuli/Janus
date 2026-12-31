using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The steward's routines: what the page reads of them, their form, and what is asked of the server.</summary>
public sealed class StewardRoutineTests
{
    private const string At = "/api/steward";
    private static readonly string[] Acts = ["4/run", "4/delete", "3/resume", "5/agree"];
    private const string View = """
        {"setup":{"step":null},"routines":{"note":"怎么用","empty":"还没有","minutes":[15,20,30],"sources":[{"id":"s1","label":"GitHub"}],
         "list":[
          {"n":3,"name":"周报","state":"paused","when":"每周五 17:00","trigger":{"kind":"schedule","cron":"0 17 * * 5"},"shape":{"kind":"weekly","hour":17,"minute":0,"day":5},"look":"这周的改动","deliver":"周报","next":"已暂停","last":{"text":"上次：没做成","ok":false},"doing":null},
          {"n":4,"name":"登录","state":"active","when":"收进提到「登录」的内容时","trigger":{"kind":"items","sources":["s1","gone"],"words":["登录","sign in"]},"shape":null,"look":"提到登录的","deliver":"回复","next":null,"last":null,"doing":"正在做…"}],
         "proposals":[{"n":5,"name":"日报","changes":"改「周报」","when":"每天 18:00","look":"今天的事","deliver":"日报","next":"下次：今天 18:00"}]},
         "messages":[{"id":"a1","kind":"routine","text":"草稿","parts":{"routine":4,"title":"例行「登录」的草稿"}}]}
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
        Assert.Equal((RoutineState.Paused, RoutineTrigger.Schedule, "已暂停", ("上次：没做成", false)), (weekly.State, weekly.Trigger, weekly.Next, weekly.Last));
        Assert.Equal((RoutineState.Active, RoutineTrigger.Items, null, null, "正在做…"), (login.State, login.Trigger, login.Next, login.Last, login.Doing));
        Assert.Equal("改「周报」", Assert.Single(view.Proposals).Changes);
        var draft = Assert.Single(store.View.Messages);
        Assert.Equal((StewardMessageKind.Routine, (4, "例行「登录」的草稿")), (draft.Kind, draft.Routine));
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
        Assert.Equal("先写交什么", (draft with { Deliver = " " }).Missing);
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
        Assert.Equal("删除例行「登录」？", service.Effects.Asked!.Title);
        Assert.DoesNotContain($"POST {At}/routines/4/delete", service.Asked);
        service.Effects.Yes = true;
        await store.Act(view.List[1], RoutineAct.Delete);
        await store.Act(view.List[1], RoutineAct.Run);
        await store.Act(view.List[0], RoutineAct.Resume);
        await store.Act(view.Proposals[0], RoutineAct.Agree);
        foreach (var path in Acts) Assert.Contains($"POST {At}/routines/{path}", service.Asked);
    });

    [Fact]
    public void An_opened_one_shows_its_history_until_it_is_gone() => Run(async () =>
    {
        var (service, store) = await Opened();
        var runs = $"{At}/routines/4/runs";
        service.Says(runs, """{"empty":"还没做过","runs":[{"id":"a1","at":"今天 09:00","how":"自动","text":"写了草稿","ok":true,"draft":"草稿"}]}""");
        await store.SeeRoutine(4);
        Assert.Equal((StewardTab.Routines, new RoutineHistory.Run("a1", "今天 09:00 · 自动 · 写了草稿", true, "草稿")), (store.Tab, store.Histories[4].Runs.Single()));
        await store.Heard([new StreamNotice.Thing(StreamNotice.Things.Steward)]);
        Assert.Equal(2, service.Count($"GET {runs}"));
        // Out of reach, what was read stays; gone, it closes.
        service.Gone = true;
        await store.ReadAll();
        Assert.Single(store.Histories);
        service.Gone = false;
        service.Says(runs, """{"message":"没有编号 4 的例行"}""", HttpStatusCode.NotFound);
        await store.ReadAll();
        Assert.Empty(store.OpenRoutines);
        Assert.Empty(store.Histories);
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
