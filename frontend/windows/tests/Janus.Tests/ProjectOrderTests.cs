using System.Net;
using Janus.Base;
using Janus.State;
using Janus.Wire;
using static Janus.Tests.OneThread;

namespace Janus.Tests;

/// <summary>The person's order of the projects: moved at once here, by the server's own rule.</summary>
public sealed class ProjectOrderTests
{
    private static readonly string[] Four = ["a", "b", "c", "d"];

    private static string Listed(string ids) => $$"""{"projects":[{{string.Join(',', ids.Select(id => $$"""{"id":"{{id}}","name":"项目{{id}}","records":[]}"""))}}]}""";

    private static string Of(AppStores s) => string.Concat(s.Root.Sidebar.ProjectIds);

    /// <summary>A service that takes every move, with the store that has read it.</summary>
    internal static async Task<(FakeService Service, AppStores Stores)> Made(string ids)
    {
        var service = new FakeService();
        var stores = new AppStores(service.Api, new(service.Effects, new()), null);
        service.Answers["/api/sidebar"] = _ => (HttpStatusCode.OK, Listed(ids));
        foreach (var id in ids)
        {
            service.Answers[$"/api/projects/{id}/place"] = _ =>
            {
                var (_, body) = service.Sent[^1];
                ids = string.Concat(new ProjectSpot(body["after"].String, body["before"].String).Moving($"{id}", [.. ids.Select(c => $"{c}")])!);
                return (HttpStatusCode.OK, $$"""{"ids":[{{string.Join(',', ids.Select(c => $"\"{c}\""))}}]}""");
            };
        }
        await stores.Root.LoadSidebar();
        return (service, stores);
    }

    /// <summary>The cases of the server's `a_project_lands_by_its_neighbours`.</summary>
    [Theory]
    [InlineData("a", "b", "c", "bacd")]
    [InlineData("d", null, "a", "dabc")]
    [InlineData("a", "d", null, "bcda")]
    [InlineData("b", "a", "c", "abcd")]
    [InlineData("a", "gone", "d", "bcad")]
    [InlineData("a", "d", "b", "bcda")]
    [InlineData("c", null, "gone", "cabd")]
    [InlineData("a", "gone", null, "bcda")]
    [InlineData("gone", "a", null, null)]
    [InlineData("a", "gone", "gone too", null)]
    [InlineData("a", "a", "a", null)]
    [InlineData("a", null, null, null)]
    public void A_project_lands_by_its_neighbours(string id, string? after, string? before, string? made) =>
        Assert.Equal(made, new ProjectSpot(after, before).Moving(id, Four) is { } ids ? string.Concat(ids) : null);

    [Fact]
    public void A_move_shows_at_once_and_goes_back_alone_when_it_is_not_taken()
    {
        var moves = new ProjectMoves();
        string Shows(string ids) => string.Concat(moves.On(new(Json.Parse(Listed(ids)))).ProjectIds);
        moves.Add("c", new(null, "a"), ["a", "b", "c"]);
        moves.Add("a", new("b", null), ["c", "a", "b"]);
        // Read meanwhile, still in the order from before; one came, one went.
        Assert.Equal(("cba", "ncba", "ca"), (Shows("abc"), Shows("nabc"), Shows("ac")));
        moves.Answered(null);
        Assert.Equal(["b", "a", "c"], moves.Again(new(Json.Parse(Listed("cba")))).ProjectIds);
        moves.Answered(["b", "a", "c"]);
        Assert.Equal("cab", Shows("cab"));
    }

    [Fact]
    public void A_move_the_server_does_not_take_goes_back() => Run(async () =>
    {
        var (service, stores) = await Made("abc");
        service.Says("/api/projects/c/place", """{"error":"旁边的项目刚被删掉"}""", HttpStatusCode.Conflict);
        var sent = stores.Root.Place("c", new(null, "a"));
        Assert.Equal("cab", Of(stores));
        Assert.False(await sent);
        Assert.Equal("abc", Of(stores));
        Assert.Single(stores.Root.Problems);
        service.Gone = true;
        Assert.False(await stores.Root.Place("c", new(null, "a")));
        Assert.Equal("abc", Of(stores));
        stores.Close();
    });

    [Fact]
    public void Moves_go_one_place_and_back_and_forth() => Run(async () =>
    {
        var (service, stores) = await Made("abc");
        var (mover, undoing) = (stores.Mover, stores.Root.Undoing);
        stores.Sidebar.Grouping = SidebarModel.By.Project;
        Assert.Equal((false, false, true, null), (mover.MayMove("a", -1), mover.MayMove("c", 1), mover.MayMove("a", 1), undoing.Last));
        mover.By("a", 1);
        mover.By("a", 1);
        mover.By("a", 1);
        Assert.Equal(("bca", "「项目a」移到了第 3 个，共 3 个"), (Of(stores), mover.Last?.Said));
        var undo = WindowCommand.All.Single(c => c.Keys == "Ctrl+Z");
        Assert.Equal((true, "撤销移动项目"), (undo.On(stores), undo.Label(stores)));
        undo.Run(stores);
        Assert.Equal("bac", Of(stores));
        var redo = WindowCommand.All.Single(c => c.Keys == "Ctrl+Y");
        Assert.Equal((true, "重做移动项目"), (redo.On(stores), redo.Label(stores)));
        redo.Run(stores);
        Assert.Equal("bca", Of(stores));
        undoing.Undo();
        undoing.Undo();
        undoing.Undo();
        Assert.Equal(("abc", false, null), (Of(stores), undo.On(stores), undo.Label(stores)));
        await Until(() => service.Sent.Count == 6 && service.Count("GET /api/sidebar") >= 7, "every move sent");
        await Task.Delay(50);
        Assert.Equal("abc", Of(stores));
        // A move of the person's own leaves nothing to do again.
        Assert.NotNull(undoing.Next);
        mover.By("b", 1);
        Assert.Null(undoing.Next);
        // Those it was between are gone.
        await Until(() => service.Sent.Count == 7, "the move sent");
        service.Says("/api/sidebar", Listed("b"));
        await stores.Root.LoadSidebar();
        undoing.Undo();
        Assert.Equal("原来旁边的项目已经不在了，没有移动", stores.Root.Toast);
        stores.Sidebar.Grouping = SidebarModel.By.State;
        Assert.False(mover.MayMove("b", 1) || mover.Begin("b", 0, (0, 0), 400));
        stores.Close();
    });

    [Fact]
    public void A_drag_lands_where_its_line_is_and_ends_with_its_project() => Run(async () =>
    {
        var (service, stores) = await Made("abcd");
        var mover = stores.Mover;
        stores.Sidebar.Grouping = SidebarModel.By.Project;
        // 「c」 pressed at 300, under what stands open in 「a」 and 「b」: its name stays there.
        Assert.True(mover.Begin("c", 300, (40, 310), 600));
        var drag = mover.Drag!;
        Assert.Equal((300, 2), (drag.Top + 2 * ProjectDrag.Row + ProjectDrag.Gap, drag.Lands));
        drag.MoveTo(40, 270);
        Assert.Equal((1, drag.Top + ProjectDrag.Row + 3), (drag.Lands, drag.Line));
        drag.MoveTo(40, 40);
        Assert.Equal((0, drag.Top + 3), (drag.Lands, drag.Line));
        drag.MoveTo(40, 560);
        Assert.Equal((3, drag.Top + 4 * ProjectDrag.Row + 3), (drag.Lands, drag.Line));
        mover.Drop();
        mover.LetGo();
        Assert.Equal("abcd", Of(stores));

        mover.Begin("c", 300, (40, 310), 600);
        mover.Drag!.MoveTo(40, 40);
        mover.LetGo();
        Assert.Equal(("cabd", null), (Of(stores), mover.Drag));

        mover.Begin("b", 300, (40, 310), 600);
        await Until(() => service.Sent.Count == 1, "the move sent");
        service.Says("/api/sidebar", Listed("cad"));
        await stores.Root.LoadSidebar();
        Assert.Null(mover.Drag);
        mover.Begin("a", 300, (40, 310), 600);
        stores.Sidebar.Grouping = SidebarModel.By.State;
        Assert.Null(mover.Drag);
        stores.Close();
    });

    [Fact]
    public void The_list_moves_on_at_the_edge_to_its_end()
    {
        string[] ids = [.. Enumerable.Range(0, 30).Select(i => $"{i}")];
        var drag = new ProjectDrag("0", 6, (40, 200), 400, () => ids);
        Assert.False(drag.Scroll());
        drag.MoveTo(40, 398);
        while (drag.Scroll()) { }
        Assert.Equal((400 - 30 * ProjectDrag.Row - ProjectDrag.Gap, 29), (drag.Top, drag.Lands));
        Assert.True(drag.Line < 400, "the line shows");
        drag.MoveTo(40, 2);
        while (drag.Scroll()) { }
        Assert.Equal((0, 0), (drag.Top, drag.Lands));
    }
}
