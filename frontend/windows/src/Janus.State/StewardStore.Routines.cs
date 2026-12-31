using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the person does with a routine or a proposal (`RoutineAct`, `backend/crates/janus-steward/src/routines/mod.rs`).</summary>
public enum RoutineAct { Agree, Decline, Pause, Resume, Delete, Run }

/// <summary>A routine being changed.</summary>
public sealed record RoutineSheet(RoutineEdit Edit) : Sheet($"routine:{Edit.N}");

/// <summary>The steward's routines, which the person sees among the briefs, each by its name: agreeing to one, pausing, changing and deleting it, having it written now, and what it wrote.</summary>
public sealed partial class StewardStore
{
    /// <summary>What the one that shows wrote.</summary>
    public Loadable<RoutineDrafts> Drafts { get; private set => Set(ref field, value); } = new Loadable<RoutineDrafts>.Idle();

    /// <summary>The draft of it that is asked for; null for the newest.</summary>
    private string? draft;

    /// <summary>Show routine <paramref name="n"/> (or the proposal of that number) among the briefs, with the draft <paramref name="id"/> or its newest.</summary>
    public Task ShowRoutine(int n, string? id = null)
    {
        Turn(n, id);
        Tab = StewardTab.Briefs;
        return ReadDrafts();
    }

    private void Turn(int n, string? id)
    {
        var page = new BriefPage.Asked(n);
        if (BriefPage != page) (BriefPage, Drafts) = (page, new Loadable<RoutineDrafts>.Idle());
        draft = id;
    }

    /// <summary>Do <paramref name="act"/> with a routine or a proposal; deleting one asks first. A change agreed to on its page goes on with what it changed.</summary>
    public async Task Act(RoutineTerms routine, RoutineAct act)
    {
        if (act == RoutineAct.Delete && !await Root.Services.Effects.Ask(new(L.Text($"删除「{routine.Name}」？"), L.Text("以后不再写，写过的也不再显示。已经放进对话的草稿留着。"), L.Text("删除")))) return;
        await Do(routine.N, act, () =>
        {
            if (BriefPage != new BriefPage.Asked(routine.N)) return;
            if (act == RoutineAct.Agree && routine is RoutineProposal { Replaces: { } changed }) Turn(changed, null);
            // The one to come shows once it is written, whichever was picked before.
            if (act == RoutineAct.Run) draft = null;
        });
    }

    /// <param name="taken">What follows here once the server took it, before what it brought is read.</param>
    /// <returns>Whether it did.</returns>
    private async Task<bool> Do(int n, RoutineAct act, Action? taken = null)
    {
        var failed = act switch { RoutineAct.Agree => L.Text("没能生效"), RoutineAct.Run => L.Text("没开始写"), _ => L.Text("没存上") };
        var did = await Change(async api =>
        {
            var answer = await api.Post($"/api/steward/routines/{n}/{act.ToString().ToLowerInvariant()}", Json.Of());
            taken?.Invoke();
            return answer;
        }, failed) is not null;
        await ReadDrafts();
        return did;
    }

    public void Edit(Routine routine) => Root.Show(new RoutineSheet(new(this, routine)));

    /// <summary>Whether the server took it.</summary>
    internal async Task<bool> Save(int routine, RoutineDraft to) => await Change(api => api.Put($"/api/steward/routines/{routine}", to.Body), L.Text("没存上")) is not null;

    /// <summary>Read what the one that shows wrote. One that is only proposed wrote nothing, and an answer that comes once another shows is dropped.</summary>
    public async Task ReadDrafts()
    {
        if (BriefShown is not { Kind: BriefKind.Routine, N: { } n }) return;
        var path = $"/api/steward/routines/{n}/drafts";
        await Root.Load($"steward drafts {n}", draft is { } id ? $"{path}?draft={Api.Q(id)}" : path, L.Text("读取这一份失败"), () => Drafts, read =>
        {
            if (BriefPage == new BriefPage.Asked(n)) Drafts = read;
        }, j => new RoutineDrafts(j));
    }
}
