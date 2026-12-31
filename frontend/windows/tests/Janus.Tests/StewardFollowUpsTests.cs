using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>Follow-ups picked and ignored or deleted together, and taking that back.</summary>
public sealed class StewardFollowUpsTests
{
    private const string At = "/api/steward", Settle = At + "/follow-ups/settle";
    private static readonly string[] Page = ["a", "b", "c", "d", "e"];

    private static string View(string open, string settled)
    {
        static string Rows(string ids, string state) => string.Join(",", ids.Select(i => $$"""{"id":"{{i}}","text":"{{i}}","state":"{{state}}"}"""));
        return $$"""
            {"name":"小管","setup":{"step":null},"messages":[],"talkable":true,
             "followUps":{"line":"","note":"","open":[{{Rows(open, "open")}}],"settled":[{{Rows(settled, "done")}}] } }
            """;
    }

    private static async Task<(FakeService, StewardStore)> Opened(string open, string settled)
    {
        var service = new FakeService();
        service.Says(At, View(open, settled));
        var store = new StewardStore(service.Store());
        store.Root.Open(new Screen.Steward());
        store.Tab = StewardTab.FollowUps;
        await store.Load();
        return (service, store);
    }

    private static string Ids(FollowUpPicks? picks) => string.Concat((picks?.Ids ?? []).Order(StringComparer.Ordinal));

    [Fact]
    public void A_click_turns_one_and_shift_picks_a_run()
    {
        var picks = FollowUpPicks.None.Turn("b", false, Page).Turn("d", true, Page);
        Assert.Equal("bcd", Ids(picks));
        picks = picks.Turn("c", false, Page);
        Assert.Equal("bd", Ids(picks));
        // Upwards from the last one clicked, leaving out nothing.
        Assert.Equal("abcd", Ids(picks.Turn("a", true, Page)));
    }

    [Fact]
    public void Shift_with_nowhere_to_start_from_picks_one()
    {
        var picks = FollowUpPicks.None.Turn("d", true, Page);
        Assert.Equal("d", Ids(picks));
        picks = picks.Keep(["a", "b", "c"]);
        Assert.Equal(("", null), (Ids(picks), picks.Anchor));
        Assert.Equal("c", Ids(picks.Turn("c", true, ["a", "b", "c"])));
    }

    [Fact]
    public void A_part_is_picked_whole_and_left_whole()
    {
        var picks = FollowUpPicks.None.Turn("d", false, Page).TurnAll(["a", "b"]);
        Assert.Equal(("abd", true, false, false), (Ids(picks), picks.All(["a", "b"]), picks.All(Page), picks.All([])));
        Assert.Equal("d", Ids(picks.TurnAll(["a", "b"])));
        // Picked in part, it is picked whole first.
        Assert.Equal("abcd", Ids(picks.TurnAll(["c", "d"])));
    }

    [Fact]
    public void What_is_still_there_stays_picked() => Run(async () =>
    {
        var (service, store) = await Opened("abc", "d");
        store.Pick();
        foreach (var f in store.View!.FollowUps.Open.Take(2)) Assert.True(store.Turn(f, range: false));
        store.TurnAll(store.View.FollowUps.Settled);
        service.Says(At, View("bcx", "da"));
        await store.Load();
        // Settled meanwhile, it is still there.
        Assert.Equal(["b", "d", "a"], store.Picked.Select(f => f.Id));
        service.Says(At, View("c", "d"));
        await store.Load();
        Assert.Equal("d", Ids(store.Picking));
        store.PickAll();
        Assert.Equal("cd", Ids(store.Picking));
        service.Says(At, View("", ""));
        await store.Load();
        Assert.Null(store.Picking);
    });

    [Fact]
    public void What_is_picked_goes_in_one_request_and_comes_back_once() => Run(async () =>
    {
        var (service, store) = await Opened("ab", "d");
        store.Pick();
        store.PickAll();
        service.Says(Settle, """{"message":"没有了"}""", HttpStatusCode.BadRequest);
        await store.SettlePicked(SettleAs.Deleted);
        // Not taken: what was picked still is.
        Assert.Equal(("abd", "没删掉", null), (Ids(store.Picking), store.Root.Problems[^1].Problem.Context, store.Root.Toast));

        service.Says(Settle, """{"changed":3,"said":"删除了 3 条","undo":"b1"}""");
        await store.SettlePicked(SettleAs.Deleted);
        Assert.Equal(Json.Parse("""{"to":"deleted","followUps":[{"id":"a","state":"open"},{"id":"b","state":"open"},{"id":"d","state":"done"}]}"""), service.Sent[^1].Body);
        Assert.Equal((null, "删除了 3 条"), (store.Picking, store.Root.Toast));

        service.Says(Settle + "/b1/undo", """{"changed":3,"said":"恢复了 3 条"}""");
        var undo = store.Root.UndoToast();
        await store.Root.UndoToast();
        await undo;
        Assert.Equal((1, "恢复了 3 条", null), (service.Count($"POST {Settle}/b1/undo"), store.Root.Toast, store.Root.ToastUndo));
        Assert.Null(store.Root.Undoing.Last);
    });

    [Fact]
    public void Ctrl_z_takes_back_the_last_first_until_the_page_is_left() => Run(async () =>
    {
        var (service, store) = await Opened("ab", "");
        var (a, b) = (store.View!.FollowUps.Open[0], store.View.FollowUps.Open[1]);
        service.Says(Settle, """{"changed":1,"said":"忽略了 1 条","undo":"b1"}""");
        await store.Settle([a], SettleAs.Dismissed);
        Assert.Equal("dismissed", service.Sent[^1].Body["to"].Str);
        service.Says(Settle, """{"changed":1,"said":"忽略了 1 条","undo":"b2"}""");
        await store.Settle([b], SettleAs.Dismissed);
        Assert.Equal("忽略跟进", store.Root.Undoing.Last?.Name);
        store.Root.Undoing.Undo();
        await Until(() => service.Count($"POST {Settle}/b2/undo") == 1, "the last one first");
        // Nothing changed, nothing to take back.
        service.Says(Settle, """{"changed":0,"said":"什么也没动","undo":null}""");
        await store.Settle([b], SettleAs.Dismissed);
        Assert.Null(store.Root.ToastUndo);
        store.LeaveFollowUps();
        Assert.Null(store.Root.Undoing.Last);
        Assert.Equal(0, service.Count($"POST {Settle}/b1/undo"));
    });

    [Fact]
    public void Another_tab_ends_picking() => Run(async () =>
    {
        var (_, store) = await Opened("ab", "");
        store.Pick();
        store.Tab = StewardTab.Today;
        Assert.Null(store.Picking);
    });

    [Fact]
    public void A_word_takes_back_only_what_it_says() => Run(async () =>
    {
        var root = new FakeService().Store();
        List<string> undone = [];
        Func<Task> Undo(string which) => () => { undone.Add(which); return Task.CompletedTask; };
        root.Show("删除了 2 条", Undo("first"));
        root.Show("删除了 2 条", Undo("second"));
        await root.UndoToast();
        root.Show("删除了 1 条", Undo("third"));
        root.Show("已复制");
        await root.UndoToast();
        Assert.Equal(["second"], undone);
    });
}
