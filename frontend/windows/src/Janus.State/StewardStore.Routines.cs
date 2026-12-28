using System.Collections.Immutable;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the person does with a routine or a proposal (`RoutineAct`, `backend/crates/janus-steward/src/routines/mod.rs`).</summary>
public enum RoutineAct { Agree, Decline, Pause, Resume, Delete, Run }

/// <summary>A routine being changed.</summary>
public sealed record RoutineSheet(RoutineEdit Edit) : Sheet($"routine:{Edit.N}");

/// <summary>The steward's routines: agreeing to one, pausing, changing, doing and deleting it, and what each did.</summary>
public sealed partial class StewardStore
{
    /// <summary>The routines opened to what they say and did, by number.</summary>
    public ImmutableHashSet<int> OpenRoutines { get; private set => Set(ref field, value); } = [];

    /// <summary>What each of those has done, by number, read again with the steward's view.</summary>
    public ImmutableDictionary<int, RoutineHistory> Histories { get; private set => Set(ref field, value); } = ImmutableDictionary<int, RoutineHistory>.Empty;

    /// <summary>Open routine <paramref name="n"/> to its history, or close it.</summary>
    public Task ShowRoutine(int n, bool open)
    {
        OpenRoutines = open ? OpenRoutines.Add(n) : OpenRoutines.Remove(n);
        return open ? ReadHistories() : Task.CompletedTask;
    }

    /// <summary>Take the person to routine <paramref name="n"/>, opened.</summary>
    public Task SeeRoutine(int n)
    {
        Tab = StewardTab.Routines;
        return ShowRoutine(n, true);
    }

    /// <summary>Do <paramref name="act"/> with a routine or a proposal; deleting one asks first.</summary>
    public async Task Act(RoutineTerms routine, RoutineAct act)
    {
        if (act == RoutineAct.Delete && !await Root.Services.Effects.Ask(new(L.Text($"删除例行「{routine.Name}」？"), L.Text("以后不再做，它的历史也不再显示。已经放进对话的草稿留着。"), L.Text("删除")))) return;
        var failed = act switch { RoutineAct.Agree => L.Text("没能生效"), RoutineAct.Run => L.Text("没开始做"), _ => L.Text("没存上") };
        await Change(api => api.Post($"/api/steward/routines/{routine.N}/{act.ToString().ToLowerInvariant()}", Json.Of()), failed);
    }

    public void Edit(Routine routine) => Root.Show(new RoutineSheet(new(this, routine)));

    /// <summary>Whether the server took it.</summary>
    internal async Task<bool> Save(int routine, RoutineDraft to) => await Change(api => api.Put($"/api/steward/routines/{routine}", to.Body), L.Text("没存上")) is not null;

    /// <summary>Read what the opened routines did; one that is gone is closed. Not reached, what was read stays.</summary>
    private async Task ReadHistories()
    {
        foreach (var n in OpenRoutines)
        {
            try { Histories = Histories.SetItem(n, new(await Root.Api.Get($"/api/steward/routines/{n}/runs"))); }
            catch (ApiException e) when (e.Status > 0) { (OpenRoutines, Histories) = (OpenRoutines.Remove(n), Histories.Remove(n)); }
            catch (ApiException) { return; }
        }
    }
}
