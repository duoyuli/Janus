using System.Collections.Immutable;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the person does with the follow-ups picked (`to` of `POST /api/steward/follow-ups/settle`): only what is still open can be ignored.</summary>
public enum SettleAs { Dismissed, Deleted }

/// <summary>The follow-ups picked while the person picks some, by id. `order` is the page's, top to bottom.</summary>
/// <param name="Anchor">The row last clicked, where a click with Shift starts from.</param>
public sealed record FollowUpPicks(ImmutableHashSet<string> Ids, string? Anchor = null)
{
    public static FollowUpPicks None { get; } = new([]);

    /// <summary>A click on row <paramref name="id"/>: picked or no longer. <paramref name="range"/> (Shift held) picks everything from the row clicked before to this one, and leaves out
    /// nothing.</summary>
    public FollowUpPicks Turn(string id, bool range, IReadOnlyList<string> order)
    {
        List<string> rows = [.. order];
        var (from, to) = (Anchor is null ? -1 : rows.IndexOf(Anchor), rows.IndexOf(id));
        if (range && from >= 0 && to >= 0) return new(Ids.Union(rows.GetRange(Math.Min(from, to), Math.Abs(from - to) + 1)), id);
        var without = Ids.Remove(id);
        return new(without.Count == Ids.Count ? Ids.Add(id) : without, id);
    }

    public bool All(IReadOnlyCollection<string> part) => part.Count > 0 && part.All(Ids.Contains);

    /// <summary>「全选」 over a part of the page, or 「取消全选」 once all of it is picked.</summary>
    public FollowUpPicks TurnAll(IReadOnlyCollection<string> part) => this with { Ids = All(part) ? Ids.Except(part) : Ids.Union(part) };

    /// <summary>The page was read again: what is no longer on it is no longer picked.</summary>
    public FollowUpPicks Keep(IReadOnlyList<string> order) => new(Ids.Intersect(order), Anchor is { } a && order.Contains(a) ? a : null);
}

/// <summary>Settling follow-ups: ticking one off, ignoring or deleting one or many together, and taking that back.</summary>
public sealed partial class StewardStore
{
    /// <summary>The follow-ups picked, while the person picks some to ignore or delete together.</summary>
    public FollowUpPicks? Picking { get; private set => Set(ref field, value); }

    /// <summary>Every follow-up on the page, top to bottom.</summary>
    private IEnumerable<FollowUp> FollowUpRows => View is { } view ? [.. view.FollowUps.Open, .. view.FollowUps.Settled] : [];

    private List<string> FollowUpOrder => [.. FollowUpRows.Select(f => f.Id)];

    /// <summary>The rows picked, in the page's order.</summary>
    public IReadOnlyList<FollowUp> Picked => Picking is { } picks ? [.. FollowUpRows.Where(f => picks.Ids.Contains(f.Id))] : [];

    public void Pick() => Picking = FollowUpPicks.None;

    public void StopPicking() => Picking = null;

    /// <summary>A click on <paramref name="followUp"/> while some are picked; whether it is picked now.</summary>
    public bool Turn(FollowUp followUp, bool range)
    {
        Picking = Picking?.Turn(followUp.Id, range, FollowUpOrder);
        return Picking?.Ids.Contains(followUp.Id) is true;
    }

    public void TurnAll(IEnumerable<FollowUp> part) => Picking = Picking?.TurnAll([.. part.Select(f => f.Id)]);

    /// <summary>Ctrl+A.</summary>
    public void PickAll() => Picking = Picking is { } picks ? picks with { Ids = picks.Ids.Union(FollowUpOrder) } : null;

    /// <summary>What is gone from the page is no longer picked, and with nothing left there is nothing to pick.</summary>
    private void KeepPicks()
    {
        if (Picking is not { } picks) return;
        var order = FollowUpOrder;
        var kept = picks.Keep(order);
        if (order.Count == 0) Picking = null;
        else if (kept.Ids.Count != picks.Ids.Count || kept.Anchor != picks.Anchor) Picking = kept;
    }

    /// <summary>Tick a follow-up off, or open it again; whether the server took it.</summary>
    public async Task<bool> Mark(FollowUp followUp, FollowUpState state) =>
        await Change(api => api.Put($"/api/steward/follow-ups/{Api.Q(followUp.Id)}", Json.Of(("state", Named(state)))), L.Text("没存上")) is not null;

    /// <summary>Ignore or delete what is picked, and be done picking once the server took it.</summary>
    public async Task SettlePicked(SettleAs how)
    {
        if (await Settle(Picked, how)) StopPicking();
    }

    /// <summary>Ignore or delete follow-ups, one or many, as the person saw them. The notice of it takes them back, and so does Ctrl+Z. Whether the server took it.</summary>
    public async Task<bool> Settle(IReadOnlyList<FollowUp> which, SettleAs how)
    {
        var place = ShownTab;
        var ask = Json.Of(("to", how.ToString().ToLowerInvariant()), ("followUps", Json.List(which.Select(f => Json.Of(("id", f.Id), ("state", Named(f.State)))))));
        if (await Change(api => api.Post("/api/steward/follow-ups/settle", ask), how == SettleAs.Dismissed ? L.Text("没忽略成") : L.Text("没删掉")) is not { } answer) return false;
        if (answer["undo"].String is { } batch)
        {
            UndoStack.Step? step = null;
            Task Back() => UndoSettled(batch, step);
            step = new(this, how == SettleAs.Dismissed ? L.Text("忽略跟进") : L.Text("删除跟进"), () =>
            {
                _ = Back();
                return null;
            });
            // Unless the list it was done in went out of sight before the answer came.
            if (place is not null && place == ShownTab) Root.Undoing.Did(step);
            Root.Show(answer["said"].Str, Back);
        }
        else Root.Show(answer["said"].Str);
        return true;
    }

    /// <summary>The tab the person sees, if they see the steward's page.</summary>
    private StewardTab? ShownTab => Root.Screen is Screen.Steward && !Root.ShowingSettings ? Tab : null;

    /// <summary>The follow-ups are out of sight: Ctrl+Z no longer takes back what was settled there.</summary>
    public void LeaveFollowUps()
    {
        Root.Undoing.Forget(this);
        StopPicking();
    }

    private async Task UndoSettled(string batch, UndoStack.Step? step)
    {
        // Gone first, so Ctrl+Z right after goes on to what was done before.
        if (step is not null) Root.Undoing.Forget(step);
        try
        {
            var answer = await Root.Api.Post($"/api/steward/follow-ups/settle/{Api.Q(batch)}/undo", Json.Of());
            await Load();
            Root.Show(answer["said"].Str);
        }
        catch (ApiException e)
        {
            Root.Fail(e, L.Text("没撤销成"), retry: () => UndoSettled(batch, null));
        }
    }

    private static string Named(FollowUpState state) => state.ToString().ToLowerInvariant();
}
