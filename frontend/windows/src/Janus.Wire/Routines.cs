using Janus.Base;

namespace Janus.Wire;

/// <summary>Whether a routine is done when its time comes (`RoutineState`, `backend/crates/janus-steward/src/store/routines.rs`), of those the page lists.</summary>
public enum RoutineState { Active, Paused }

/// <summary>What starts a routine (`Trigger`, in the same file): the clock, or items that came in.</summary>
public enum RoutineTrigger { Schedule, Items }

/// <summary>What the person asked the steward once to do from then on (`routines` of its view, `backend/crates/janus-steward/src/routines/view.rs`).</summary>
public sealed class RoutinesView(Json j) : Served(j)
{
    public Many<Routine> List { get; } = [.. j["list"].Array.Select(r => new Routine(r))];
    /// <summary>Those that wait for the person to agree.</summary>
    public Many<RoutineProposal> Proposals { get; } = [.. j["proposals"].Array.Select(p => new RoutineProposal(p))];
    /// <summary>The sources a routine by items may be for.</summary>
    public Many<(string Id, string Label)> Sources { get; } = [.. j["sources"].Array.Select(s => (s["id"].Str, s["label"].Str))];
    /// <summary>The minutes offered for "every few minutes".</summary>
    public Many<int> Minutes { get; } = [.. j["minutes"].Array.Select(m => m.Int ?? 0)];
    /// <summary>What is said while there is none, and how they work.</summary>
    public string Empty { get; } = j["empty"].Str;
    public string Note { get; } = j["note"].Str;
}

/// <summary>What the steward understood it is to do, in words: when, what it looks at and what it writes.</summary>
public abstract class RoutineTerms(Json j) : Served(j)
{
    /// <summary>What it is called by in the conversation and at the service.</summary>
    public int N { get; } = j["n"].Int ?? 0;
    public string Name { get; } = j["name"].Str;
    public string When { get; } = j["when"].Str;
    public string Look { get; } = j["look"].Str;
    public string Deliver { get; } = j["deliver"].Str;
    /// <summary>「下次：明天 17:00」, or that it is paused; null for one by items.</summary>
    public string? Next { get; } = j["next"].String;
}

public sealed class Routine(Json j) : RoutineTerms(j)
{
    public RoutineState State { get; } = j["state"].Named(RoutineState.Active);
    public RoutineTrigger Trigger { get; } = j["trigger"]["kind"].Named(RoutineTrigger.Schedule);
    /// <summary>Of one by the clock: its cron expression, and the shape the server reads in it.</summary>
    public string Cron { get; } = j["trigger"]["cron"].Str;
    public Json Shape { get; } = j["shape"];
    /// <summary>Of one by items: the sources that count (none: any), and the words an item holds one of.</summary>
    public Many<string> Sources { get; } = [.. j["trigger"]["sources"].Strings];
    public Many<string> Words { get; } = [.. j["trigger"]["words"].Strings];
    /// <summary>What came of the last time, and whether that went well; null before the first.</summary>
    public (string Text, bool Ok)? Last { get; } = j["last"]["text"].String is { } text ? (text, j["last"]["ok"].Truthy) : null;
    /// <summary>What it is at now; null while it is not being done.</summary>
    public string? Doing { get; } = j["doing"].String;
}

public sealed class RoutineProposal(Json j) : RoutineTerms(j)
{
    /// <summary>「改「周报」」: the routine it changes; null for a new one.</summary>
    public string? Changes { get; } = j["changes"].String;
}

/// <summary>The times a routine was done, the newest first (`GET /api/steward/routines/{n}/runs`).</summary>
public sealed class RoutineHistory(Json j) : Served(j)
{
    /// <param name="Line">When, why then and what came of it.</param>
    /// <param name="Draft">The draft whole, when it wrote one.</param>
    public sealed record Run(string Id, string Line, bool Ok, string? Draft);

    public Many<Run> Runs { get; } = [.. j["runs"].Array.Select(r => new Run(r["id"].Str, $"{r["at"].Str} · {r["how"].Str} · {r["text"].Str}", r["ok"].Truthy, r["draft"].String))];
    public string Empty { get; } = j["empty"].Str;
}
