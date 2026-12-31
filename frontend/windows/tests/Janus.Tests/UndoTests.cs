using Janus.State;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The order of the projects and the follow-ups settled undo in one row: the last thing done first, whichever it was, and nothing that is out of sight.</summary>
public sealed class UndoTests
{
    private const string Settle = "/api/steward/follow-ups/settle";

    /// <summary>Three projects in the sidebar, and the steward's page on its follow-ups.</summary>
    private static async Task<(FakeService, AppStores)> Made()
    {
        var (service, stores) = await ProjectOrderTests.Made("abc");
        service.Says("/api/steward", """{"followUps":{"open":[{"id":"f","text":"跟进","state":"open"}],"settled":[]}}""");
        stores.Sidebar.Grouping = SidebarModel.By.Project;
        stores.Root.Open(new Screen.Steward());
        stores.Steward.Tab = StewardTab.FollowUps;
        await stores.Steward.Load();
        return (service, stores);
    }

    private static string Order(AppStores stores) => string.Concat(stores.Root.Sidebar.ProjectIds);

    private static async Task Delete(FakeService service, AppStores stores, string batch)
    {
        service.Says(Settle, $$"""{"changed":1,"said":"删除了 1 条","undo":"{{batch}}"}""");
        await stores.Steward.Settle([stores.Steward.View!.FollowUps.Open[0]], SettleAs.Deleted);
    }

    private static int Back(FakeService service, string batch) => service.Count($"POST {Settle}/{batch}/undo");

    private static WindowCommand At(string keys) => WindowCommand.All.Single(c => c.Keys == keys);

    [Fact]
    public void A_move_after_a_batch_goes_back_first() => Run(async () =>
    {
        var (service, stores) = await Made();
        await Delete(service, stores, "b1");
        stores.Mover.By("a", 1);
        Assert.Equal(("bac", "撤销移动项目"), (Order(stores), At("Ctrl+Z").Label(stores)));
        At("Ctrl+Z").Run(stores);
        Assert.Equal(("abc", 0, "撤销删除跟进"), (Order(stores), Back(service, "b1"), At("Ctrl+Z").Label(stores)));
        At("Ctrl+Z").Run(stores);
        await Until(() => Back(service, "b1") == 1, "then the batch");
        Assert.False(At("Ctrl+Z").On(stores));
        // The move can be done again, the batch not.
        At("Ctrl+Y").Run(stores);
        Assert.Equal(("bac", false), (Order(stores), At("Ctrl+Y").On(stores)));
        stores.Close();
    });

    [Fact]
    public void A_batch_after_a_move_goes_back_first() => Run(async () =>
    {
        var (service, stores) = await Made();
        stores.Mover.By("a", 1);
        await Delete(service, stores, "b1");
        await Delete(service, stores, "b2");
        At("Ctrl+Z").Run(stores);
        await Until(() => Back(service, "b2") == 1, "the last batch");
        Assert.Equal(("bac", 0), (Order(stores), Back(service, "b1")));
        // The notice's own 「撤销」 takes its batch out of the row.
        await Delete(service, stores, "b3");
        await stores.Root.UndoToast();
        Assert.Equal(1, Back(service, "b3"));
        At("Ctrl+Z").Run(stores);
        await Until(() => Back(service, "b1") == 1, "the one before");
        Assert.Equal("bac", Order(stores));
        At("Ctrl+Z").Run(stores);
        Assert.Equal(("abc", 1, 1, false), (Order(stores), Back(service, "b2"), Back(service, "b3"), At("Ctrl+Z").On(stores)));
        stores.Close();
    });

    [Fact]
    public void What_is_out_of_sight_is_not_taken_back() => Run(async () =>
    {
        var (service, stores) = await Made();
        foreach (var leave in new Action[] { () => stores.Steward.Tab = StewardTab.Wiki, () => stores.Steward.Tab = null, stores.Steward.LeaveFollowUps })
        {
            stores.Steward.Tab = StewardTab.FollowUps;
            await Delete(service, stores, "b1");
            leave();
            Assert.False(At("Ctrl+Z").On(stores));
        }
        // The answer comes once another tab shows.
        stores.Steward.Tab = StewardTab.FollowUps;
        var late = Delete(service, stores, "b1");
        stores.Steward.Tab = StewardTab.Wiki;
        await late;
        Assert.False(At("Ctrl+Z").On(stores));

        // A move stays when the page is left, and goes with the order.
        stores.Mover.By("a", 1);
        stores.Root.Open(new Screen.Inbox());
        Assert.True(At("Ctrl+Z").On(stores));
        foreach (var (hide, show) in new (Action, Action)[]
        {
            (() => stores.Sidebar.Grouping = SidebarModel.By.State, () => stores.Sidebar.Grouping = SidebarModel.By.Project),
            (() => stores.Sidebar.Open = false, () => stores.Sidebar.Open = true),
            (stores.Root.OpenSettings, stores.Root.GoBack),
        })
        {
            hide();
            Assert.False(At("Ctrl+Z").On(stores) || At("Ctrl+Y").On(stores));
            show();
            stores.Mover.By("a", 1);
            stores.Mover.By("a", -1);
            At("Ctrl+Z").Run(stores);
            Assert.True(At("Ctrl+Z").On(stores) && At("Ctrl+Y").On(stores));
            At("Ctrl+Z").Run(stores);
            Assert.Equal("bac", Order(stores));
        }
        Assert.Equal(0, Back(service, "b1"));
        stores.Close();
    });
}
