using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Where a project goes, by the two it comes between; null is that end of the list. Named by its neighbours, it holds for a list others were added to or deleted from
/// since (`Between` in `backend/crates/janus-library/src/order.rs`).</summary>
public sealed record ProjectSpot(string? After, string? Before)
{
    /// <summary>Between those at <paramref name="gap"/> - 1 and <paramref name="gap"/> of <paramref name="others"/>, the list without the project.</summary>
    public static ProjectSpot At(int gap, IReadOnlyList<string> others) => new(gap > 0 ? others[gap - 1] : null, gap < others.Count ? others[gap] : null);

    internal Json Json => Json.Of(("after", After), ("before", Before));

    /// <summary><paramref name="ids"/> with <paramref name="id"/> moved here, as the server will have it; null when neither neighbour is there.</summary>
    public IReadOnlyList<string>? Moving(string id, IReadOnlyList<string> ids)
    {
        if (!ids.Contains(id)) return null;
        List<string> others = [.. ids.Where(i => i != id)];
        var (after, before) = (After is null ? -1 : others.IndexOf(After), Before is null ? -1 : others.IndexOf(Before));
        int? gap = after >= 0 ? after + 1 : before >= 0 ? before : (After, Before) switch
        {
            (null, not null) => 0,
            (not null, null) => others.Count,
            _ => null,
        };
        if (gap is not { } at) return null;
        others.Insert(at, id);
        return others;
    }
}

/// <summary>The moves the server has not answered for. The sidebar shows them made: one read meanwhile still has the projects where they were.</summary>
public sealed class ProjectMoves
{
    private readonly Queue<(string Id, ProjectSpot To)> waiting = [];
    /// <summary>The order the server last had, which the list goes back to when it does not take a move.</summary>
    private IReadOnlyList<string> settled = [];

    /// <summary>The request on its way, which the next one waits for: they arrive in the order they were made.</summary>
    internal Task Sending { get; set; } = Task.CompletedTask;

    public void Add(string id, ProjectSpot to, IReadOnlyList<string> ids)
    {
        if (waiting.Count == 0) settled = ids;
        waiting.Enqueue((id, to));
    }

    /// <summary>The first was answered: with the order that made, or not taken (null).</summary>
    public void Answered(IReadOnlyList<string>? ids)
    {
        waiting.Dequeue();
        settled = ids ?? settled;
    }

    public SidebarView On(SidebarView view) => waiting.Count == 0 ? view : view.Ordered(waiting.Aggregate(view.ProjectIds, (ids, move) => move.To.Moving(move.Id, ids) ?? ids));

    /// <summary><paramref name="view"/> as the server last had it, with what still waits.</summary>
    public SidebarView Again(SidebarView view) => On(view.Ordered(settled));
}

/// <summary>The order of the projects, which the person puts them in in the sidebar and every list of them has.</summary>
public sealed partial class AppStore
{
    private readonly ProjectMoves moves = new();

    /// <summary>Move project <paramref name="id"/> to <paramref name="spot"/>: at once here, then on the server. Whether the server took it; one it does not take goes back.</summary>
    public Task<bool> Place(string id, ProjectSpot spot)
    {
        moves.Add(id, spot, Sidebar.ProjectIds);
        Sidebar = moves.On(Sidebar);
        var sent = Send(moves.Sending);
        moves.Sending = sent;
        return sent;

        async Task<bool> Send(Task before)
        {
            await before;
            IReadOnlyList<string>? ids = null;
            try { ids = [.. (await Api.Post($"/api/projects/{Api.Q(id)}/place", spot.Json))["ids"].Strings]; }
            catch (ApiException e) { Fail(e, L.Text("移动项目失败")); }
            moves.Answered(ids);
            // A read asked for before the answer has the order from before it.
            order.Land("sidebar", order.Begin("sidebar"));
            Sidebar = moves.Again(Sidebar);
            await LoadSidebar();
            return ids is not null;
        }
    }
}
