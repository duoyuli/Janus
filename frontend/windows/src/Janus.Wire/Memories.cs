using Janus.Base;

namespace Janus.Wire;

/// <summary>Something kept of a project for whoever works there next, as the server words it (`GET /api/projects/{id}/memories`); an earlier version of one, or one a
/// consolidation took out, reads the same.</summary>
public sealed class Memory(Json j) : Served(j)
{
    private static readonly string[] Beside = ["basisLabel", "origin", "usage", "refsLine", "externalLabel"];

    public string Id { get; } = j["id"].Str;
    public string Project { get; } = j["project"].Str;
    public string Title { get; } = j["title"].Str;
    /// <summary>The line a search shows.</summary>
    public string Hook { get; } = j["hook"].Str;
    public string Body { get; } = j["body"].Str;
    /// <summary>What sort of thing it is, in a word.</summary>
    public string Kind { get; } = j["kindLabel"].Str;
    public string KindId { get; } = j["kind"].Str;
    /// <summary>How sure it is: said, checked or inferred.</summary>
    public string Basis { get; } = j["basisLabel"].Str;
    /// <summary>Why it needs a look, as the server judges it; null for one that does not.</summary>
    public string? Attention { get; } = j["attentionLabel"].Str is { Length: > 0 } why ? why : null;
    /// <summary>The files it rests on.</summary>
    public Many<string> Files { get; } = [.. j["refs"].Array.Select(r => r["path"].Str)];
    /// <summary>The piece of work it was written in, to open; null once that is gone.</summary>
    public (string Id, Owner Owner, string Title)? Record { get; } =
        j["recordId"].String is { } id && j["recordOwner"].String is { } owner && j["recordTitle"].String is { } title ? (id, Owners.Of(owner), title) : null;
    /// <summary>Who wrote it, and in what.</summary>
    public string Writer { get; } = j["source"].Str;
    /// <summary>It as a line of the project's shared context.</summary>
    public string Line { get; } = j["sharedContextLine"].Str;
    /// <summary>When and why a consolidation took it out, and until when it can come back.</summary>
    public (string Said, string Until) TakenOut { get; } = (j["takenOut"].Str, j["keptUntil"].Str);
    /// <summary>Which version it is, and what ended that; only of an earlier one.</summary>
    public (int Seq, string Ended) Version { get; } = (j["seq"].Int ?? 0, j["ended"].Str);

    /// <summary>Who wrote it last and where, and when.</summary>
    public string Source => $"{Writer} · {Format.When(Json["updatedAt"].Double ?? 0, Format.NowMs())}";

    /// <summary>What the server says beside it, a line each: what it rests on, where it first came from, how often it was found, its files and how they are now, and whether its writer had
    /// read outside content.</summary>
    public IEnumerable<string> Facts => Beside.Select(k => Json[k].Str).Where(s => s.Length > 0);
}

/// <summary>A project's memory: what is in it, what a consolidation took out, and its consolidation.</summary>
public sealed class ProjectMemory(Json j) : Served(j)
{
    public Many<Memory> All { get; } = [.. j["memories"].Array.Select(m => new Memory(m))];
    /// <summary>The kinds there are, in the server's order.</summary>
    public Many<(string Id, string Label)> Kinds { get; } = [.. j["kinds"].Array.Select(k => (k["id"].Str, k["label"].Str))];
    public Many<Memory> TakenOut { get; } = [.. j["takenOut"].Array.Select(m => new Memory(m))];
    /// <summary>The consolidation at work, by its session; null while none is.</summary>
    public string? Running { get; } = j["consolidation"]["running"].String;
    /// <summary>There is something new to consolidate.</summary>
    public bool CanStart { get; } = j["consolidation"]["canStart"].Truthy;
    /// <summary>Why none can start now.</summary>
    public string StartNote { get; } = j["consolidation"]["startNote"].Str;
    /// <summary>Its folder is a repository, whose commits can be read too.</summary>
    public bool Repository { get; } = j["consolidation"]["repository"].Truthy;
    /// <summary>The last consolidation: its session, what it came to, when.</summary>
    public (string Solo, string Said, double At)? Last { get; } =
        j["consolidation"]["last"]["solo"].String is { } solo ? (solo, j["consolidation"]["last"]["label"].Str, j["consolidation"]["last"]["at"].Double ?? 0) : null;
}

/// <summary>What a consolidation changed, memory by memory (`GET /api/memories/consolidations/{solo}`).</summary>
public sealed class ConsolidationChanges(Json j) : Served(j)
{
    /// <summary>One change: what it did to which, why, and the memory before and after; null where there was none.</summary>
    public sealed record Change(string Did, string Title, string Why, (string Title, string Body)? Before, (string Title, string Body)? After);

    public Many<Change> All { get; } = [.. j["changes"].Array.Select(c => new Change(c["did"].Str, c["title"].Str,
        string.Join('\n', new[] { c["reason"].Str, c["state"].Str }.Where(s => s.Length > 0)), Side(c["before"]), Side(c["after"])))];
    public bool CanUndo { get; } = j["canUndo"].Truthy;
    /// <summary>That it was undone, when, and what that left; null while it was not.</summary>
    public string? Undone { get; } = j["undone"].String;

    private static (string, string)? Side(Json m) => m.IsNull ? null : (m["title"].Str, m["body"].Str);
}

/// <summary>What a consolidation came to, as its page says it beside the conversation (in its record's view).</summary>
/// <param name="Done">In the agent's words; null before it is done.</param>
/// <param name="Unfinished">Why it stopped short; null when it did not.</param>
/// <param name="Problem">The agent's own words on that, when it failed with some.</param>
public sealed record ConsolidationOutcome(string Title, string? Done, string? Unfinished, Problem? Problem)
{
    internal ConsolidationOutcome(Json j) : this(j["page"]["title"].Str, j["consolidated"]["text"].String, j["page"]["unfinished"].String, Problem.Of(j["run"]["problem"])) { }
}
