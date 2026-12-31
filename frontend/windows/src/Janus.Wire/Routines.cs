using Janus.Base;

namespace Janus.Wire;

/// <summary>What starts a routine (`Trigger`, `backend/crates/janus-steward/src/store/routines.rs`): the clock, or items that came in.</summary>
public enum RoutineTrigger { Schedule, Items }

/// <summary>What the person asked the steward to write from then on (`routines` of its view, `backend/crates/janus-steward/src/routines/view.rs`). On the page these are among the briefs, each by its name.</summary>
public sealed class RoutinesView(Json j) : Served(j)
{
    public Many<Routine> List { get; } = [.. j["list"].Array.Select(r => new Routine(r))];
    /// <summary>Those that wait for the person to agree.</summary>
    public Many<RoutineProposal> Proposals { get; } = [.. j["proposals"].Array.Select(p => new RoutineProposal(p))];
    /// <summary>The sources a routine by items may be for.</summary>
    public Many<(string Id, string Label)> Sources { get; } = [.. j["sources"].Array.Select(s => (s["id"].Str, s["label"].Str))];
    /// <summary>The minutes offered for "every few minutes".</summary>
    public Many<int> Minutes { get; } = [.. j["minutes"].Array.Select(m => m.Int ?? 0)];
    /// <summary>How they work.</summary>
    public string Note { get; } = j["note"].Str;
    /// <summary>How to have it write one more.</summary>
    public BriefInvite Add { get; } = BriefInvite.Of(j["add"]);
}

/// <param name="Examples">What the person could say, each to put into the box.</param>
public sealed record BriefInvite(string Title, string Note, Many<string> Examples)
{
    public static BriefInvite Of(Json j) => new(j["title"].Str, j["note"].Str, [.. j["examples"].Strings]);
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
    /// <summary>「下次：明天 17:00」; null for one by items, and for one that is paused.</summary>
    public string? Next { get; } = j["next"].String;
}

public sealed class Routine(Json j) : RoutineTerms(j)
{
    public RoutineTrigger Trigger { get; } = j["trigger"]["kind"].Named(RoutineTrigger.Schedule);
    /// <summary>Of one by the clock: its cron expression, and the shape the server reads in it.</summary>
    public string Cron { get; } = j["trigger"]["cron"].Str;
    public Json Shape { get; } = j["shape"];
    /// <summary>Of one by items: the sources that count (none: any), and the words an item holds one of.</summary>
    public Many<string> Sources { get; } = [.. j["trigger"]["sources"].Strings];
    public Many<string> Words { get; } = [.. j["trigger"]["words"].Strings];
}

public sealed class RoutineProposal(Json j) : RoutineTerms(j)
{
    /// <summary>「改「周报」」, and the routine that is; null for a new one.</summary>
    public string? Changes { get; } = j["changes"].String;
    public int? Replaces { get; } = j["replaces"].Int;
}

/// <summary>What a routine wrote, the newest first, and one of them whole (`GET /api/steward/routines/{n}/drafts`).</summary>
public sealed class RoutineDrafts(Json j) : Served(j)
{
    public Many<BriefDay> Days { get; } = [.. j["days"].Array.Select(BriefDay.Of)];
    /// <summary>The one asked for, or the newest; null while there is none.</summary>
    public RoutineText? Draft { get; } = j["draft"].IsNull ? null : new(j["draft"]["id"].Str, j["draft"]["title"].Str, j["draft"]["meta"].Str, j["draft"]["text"].Str);
}

/// <param name="Title">What it is called when the person asks about it.</param>
/// <param name="Meta">When and why it was written, and where else it went.</param>
public sealed record RoutineText(string Id, string Title, string Meta, string Text);
