using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A routine as its form holds it.</summary>
public sealed record RoutineDraft
{
    private static readonly char[] Between = [',', '，', '、', ';', '；', '\n', '\r'];

    public string Name { get; init; } = "";
    public RoutineTrigger Trigger { get; init; }
    public ScheduleDraft When { get; init; } = new();
    /// <summary>The sources that count, by id; none for any.</summary>
    public Many<string> Sources { get; init; } = [];
    /// <summary>It was for sources of which none is left: with none picked it would be for any instead.</summary>
    public bool SourcesGone { get; private init; }
    /// <summary>The words an item holds one of, as typed: parted by commas.</summary>
    public string Words { get; init; } = "";
    public string Look { get; init; } = "";
    public string Deliver { get; init; } = "";

    /// <param name="offered">The sources the form offers: one taken away has no box to leave it out with.</param>
    public static RoutineDraft Of(Routine r, IEnumerable<string> offered) => new()
    {
        Name = r.Name, Trigger = r.Trigger, Look = r.Look, Deliver = r.Deliver, When = r.Trigger == RoutineTrigger.Schedule ? ScheduleDraft.Of(r.Cron, r.Shape) : new(),
        Sources = [.. r.Sources.Intersect(offered)], SourcesGone = r.Sources.Count > 0 && !r.Sources.Intersect(offered).Any(), Words = string.Join(L.Text("、"), r.Words),
    };

    /// <summary>Count the items of <paramref name="source"/>, or no longer.</summary>
    public RoutineDraft With(string source, bool on) => this with { Sources = on ? [.. Sources.Where(s => s != source), source] : [.. Sources.Where(s => s != source)] };

    private IEnumerable<string> Picks => Words.Split(Between, StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);

    /// <summary>What saving it sends (`RoutineTerms`, `backend/crates/janus-steward/src/store/routines.rs`).</summary>
    public Json Body => Json.Of(("name", Name), ("look", Look), ("deliver", Deliver), ("trigger", Trigger switch
    {
        RoutineTrigger.Schedule => Json.Of(("kind", "schedule"), ("cron", When.Schedule ?? "")),
        _ => Json.Of(("kind", "items"), ("sources", Json.List(Sources.Select(s => (Json)s))), ("words", Json.List(Picks.Select(w => (Json)w)))),
    }));

    /// <summary>What is still to fill in; null when only the schedule is left to check.</summary>
    public string? Missing => string.IsNullOrWhiteSpace(Name) ? L.Text("先起个名字")
        : Trigger == RoutineTrigger.Items && Sources.Count == 0 && SourcesGone ? L.Text("原来选的信息源不在了，先重新选一个")
        : Trigger == RoutineTrigger.Items && Sources.Count == 0 && !Picks.Any() ? L.Text("先选信息源，或写几个关键词")
        : string.IsNullOrWhiteSpace(Look) ? L.Text("先写看什么") : string.IsNullOrWhiteSpace(Deliver) ? L.Text("先写交什么") : null;
}

/// <summary>A routine while its form is open.</summary>
public sealed class RoutineEdit : Observable
{
    private readonly StewardStore store;
    private readonly RoutineDraft was;

    public RoutineEdit(StewardStore store, Routine routine)
    {
        (this.store, N) = (store, routine.N);
        Now = was = RoutineDraft.Of(routine, store.View?.Routines.Sources.Select(s => s.Id) ?? []);
    }

    public int N { get; }
    public RoutineDraft Now { get; set => Set(ref field, value); }
    /// <summary>The person changed it.</summary>
    public bool Dirty => Now != was;

    /// <summary>Save it; what it is written in closes once the server took it.</summary>
    public async Task Save()
    {
        if (await store.Save(N, Now) && store.Root.Sheet is RoutineSheet open && open.Edit == this) store.Root.CloseSheet();
    }
}
