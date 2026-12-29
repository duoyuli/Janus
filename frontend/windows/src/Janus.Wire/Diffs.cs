using Janus.Base;

namespace Janus.Wire;

/// <summary>A saved diff to review: a subtask's, or the whole run's.</summary>
public sealed class Output(Json j) : Served(j)
{
    public string Name { get; } = j["name"].Str;
    public string Path { get; } = j["path"].Str;
    /// <summary>The subtask it belongs to; empty for the whole run's.</summary>
    public string Subtask { get; } = j["subtask"].Str;
    public int Seq { get; } = j["seq"].Int ?? 0;
    /// <summary>The whole run's changes: everything a merge brings back, the lead's own edits included.</summary>
    public bool OfRun { get; } = j["kind"].Str == "run_changes";
    /// <summary>Changes to review; any other is a file to open.</summary>
    public bool IsDiff { get; } = j["kind"].Str is "run_changes" or "subtask_changes";
    /// <summary>What it is, in words.</summary>
    public string About { get; } = j["desc"].Str;
    /// <summary>The start of its SHA-256.</summary>
    public string Hash { get; } = j["hash"].Str;
    public int Attempt { get; } = j["attempt"].Int ?? 0;
}

/// <summary>The files of a diff one reply lists (`GET {record}/diff`): <see cref="Total"/> in the diff, <see cref="Matched"/> by the search, the first of them listed.</summary>
public sealed record DiffList(Many<DiffFile> Files, int Total, int Matched)
{
    public static DiffList Of(Json j) => new([.. j["files"].Array.Select(DiffFile.Of)], j["total"].Int ?? 0, j["matched"].Int ?? 0);

    /// <summary>A diff with more files than one list holds is searched by path.</summary>
    public bool Searchable(string query) => Total > Files.Count || query.Length > 0;

    public string Heading(bool searching)
    {
        var n = searching ? Matched : Total;
        var found = searching ? L.Text($"找到 {n} 个文件") : L.Text($"{n} 个文件");
        return Files.Count < n ? L.Text($"{found}，列出前 {Files.Count} 个") : found;
    }

    /// <summary>The files of a chat's copy: what its agent changed, then what the person had not committed. Counted only when every file is listed.</summary>
    public Many<(string Title, Many<DiffFile> Files)> OfCopy(bool searching)
    {
        var whole = !searching && Files.Count == Total;
        Many<DiffFile> theirs = [.. Files.Where(f => !f.Carried)], brought = [.. Files.Where(f => f.Carried)];
        (string Title, Many<DiffFile> Files)[] groups =
        [
            (whole ? L.Text($"它改的 {theirs.Count} 个") : L.Text("它改的"), theirs),
            (whole ? L.Text($"你原来没提交、带进来的 {brought.Count} 个") : L.Text("你原来没提交、带进来的"), brought),
        ];
        return [.. groups.Where(g => g.Files.Count > 0)];
    }
}

/// <summary>One file of a saved diff as the server parsed it (`backend/crates/janus-model/src/run/diff/mod.rs`). <see cref="Hunks"/> is null when the list left them out;
/// <see cref="Carried"/>, the person had it uncommitted before the chat began, and the agent has not touched it.</summary>
public sealed record DiffFile(int Id, string Path, Many<DiffHunk>? Hunks, int Added, int Removed, int Cut, bool Untracked, bool Carried)
{
    public static DiffFile Of(Json j) => new(j["id"].Int ?? 0, j["path"].Str, j["hunks"].IsNull ? null : [.. j["hunks"].Array.Select(DiffHunk.Of)],
        j["added"].Int ?? 0, j["removed"].Int ?? 0, j["cut"].Int ?? 0, j["untracked"].Truthy, j["carried"].Truthy);
}

public sealed record DiffHunk(int Id, string Header, Many<DiffLine> Lines)
{
    public static DiffHunk Of(Json j) => new(j["id"].Int ?? 0, j["header"].Str, [.. j["lines"].Array.Select(DiffLine.Of)]);
}

/// <summary>A line, by its id in the whole diff, numbered on the sides it is on.</summary>
public sealed record DiffLine(int Id, DiffLine.Kinds Kind, string Text, int? Old, int? New)
{
    public enum Kinds { Context, Added, Removed }

    public static DiffLine Of(Json j) => new(j["id"].Int ?? 0, j["kind"].Named(Kinds.Context), j["text"].Str, j["old"].Int, j["new"].Int);

    public string Mark => Kind switch { Kinds.Added => "+ ", Kinds.Removed => "− ", _ => "  " };
}

/// <summary>What a record's view says of its changes: the diffs to review, where the result goes, and what a conversation's one person edited.</summary>
public sealed class Changes(Json view) : Served(Json.List([view["page"]["inspector"]["diffs"], view["page"]["git"], view["subtasks"], view["sessions"][Lead], view["diffs"], view["run"]["workdir"], view["run"]["kind"], view["title"]]))
{
    private const string Lead = "member:lead";
    private readonly Dictionary<string, (string Member, string Title)> subtasks =
        view["subtasks"].Array.GroupBy(t => t["id"].Str).ToDictionary(g => g.Key, g => (g.Last()["member"].Str, g.Last()["title"].Str));

    public static readonly Changes None = new(Json.Null);

    public Many<Output> Diffs { get; } = [.. view["page"]["inspector"]["diffs"].Array.Select(d => new Output(d))];
    public GitPlace? Git { get; } = view["page"]["git"] is { IsNull: false } git ? new(git) : null;
    public Many<EditedFile> Edited { get; } = [.. view["sessions"][Lead]["edited"].Array.Select(f => EditedFile.Of(f, view["diffs"]))];
    /// <summary>The lead still hears what is written on a diff.</summary>
    public bool Heard { get; } = view["sessions"][Lead]["mode"]["enabled"].Truthy;
    public string Folder { get; } = view["run"]["workdir"].Str;
    /// <summary>A chat's: one person's, in a copy of the repository.</summary>
    public bool OfChat { get; } = view["run"]["kind"].Str == "chat";
    /// <summary>What the record is called.</summary>
    public string Title { get; } = view["title"].Str;

    /// <summary>Who did <paramref name="output"/>'s subtask, when that is not the lead.</summary>
    public string? Doer(Output output) =>
        !output.OfRun && subtasks.GetValueOrDefault(output.Subtask).Member is { Length: > 0 } member && member != "lead" ? member : null;

    public string Label(Output output) =>
        output.OfRun ? L.Text("整个任务") : $"{output.Subtask} {(subtasks.TryGetValue(output.Subtask, out var t) ? t.Title : output.Name)}";
}

/// <summary>A file an agent changed with its editing tools, with those edits where the view brought them.</summary>
public sealed record EditedFile(string Path, int Added, int Removed, Many<CallDiff> Edits)
{
    public static EditedFile Of(Json j, Json diffs) => new(j["path"].Str, j["added"].Int ?? 0, j["removed"].Int ?? 0,
        [.. j["changes"].Array.Select(c => diffs[$"{c["seq"].Int}"][c["index"].Int ?? 0]).Where(d => !d.IsNull).Select(CallDiff.Of)]);
}

/// <summary>Where the run's code was made from and where its result goes, as the server words it.</summary>
public sealed class GitPlace(Json j) : Served(j)
{
    public sealed record Target(string Label, bool Chosen, Json Body);

    public string From { get; } = j["from"].Str;
    public string To { get; } = j["to"].Str;
    /// <summary>How to see a result that went to a branch of its own.</summary>
    public (string Text, string Command)? Look { get; } = j["look"] is { IsNull: false } look ? (look["text"].Str, look["command"].Str) : null;
    public Many<Target> Targets { get; } = [.. j["targets"].Array.Select(t => new Target(t["label"].Str, t["chosen"].Truthy, t["body"]))];
}
