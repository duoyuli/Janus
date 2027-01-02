using Janus.Base;

namespace Janus.Wire;

/// <summary>The words and the tone of a state, as the server says it (`Pill`).</summary>
public sealed record Pill(string Text, Tone Tone)
{
    public static Pill Of(Json j) => new(j["text"].Str, j["tone"].Named(Tone.Gray));
}

/// <summary>Who else than the person starts work.</summary>
public enum Starter { Loop, Steward, Chat }

/// <summary>A task or a chat as every list shows it (`ListedRecord`, `backend/crates/janus-holding/src/lists.rs`).</summary>
public sealed class RecordRow(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public Owner Owner { get; } = Owners.Of(j["owner"].Str);
    public string Title { get; } = j["title"].Str;
    /// <summary>Who does it, the lead first.</summary>
    public Many<Person> People { get; } = [.. j["people"].Array.Select(Person.Of)];
    public Pill Label { get; } = Pill.Of(j["label"]);
    /// <summary>How many things in the inbox are this one's.</summary>
    public int Waiting { get; } = j["waiting"].Int ?? 0;
    /// <summary>The words at the end of its row: what it waits for, how it stands, or when it last moved.</summary>
    public string Time { get; } = j["time"].Str;
    public bool AtWork { get; } = j["atWork"].Truthy;
    /// <summary>Its project; null for a temporary chat.</summary>
    public string? Project { get; } = j["project"].String;
    public string? ProjectName { get; } = j["projectName"].String;
    /// <summary>Who started it, when that was not the person.</summary>
    public Starter? From { get; } = j["origin"].Str switch { "loop" => Starter.Loop, "steward" => Starter.Steward, "chat" => Starter.Chat, _ => null };
    /// <summary>What it handed out; null for nothing.</summary>
    public UnderRecord? Under { get; } = j["under"] is { IsNull: false } under ? new(under["waiting"].Int ?? 0, under["label"].Str, [.. under["records"].Array.Select(r => new RecordRow(r))], under["more"].Int ?? 0) : null;
    /// <summary>How its row ends, and whether that asks something of the person: what it waits for itself comes first, then what waits in the work <paramref name="folded"/> away under it.</summary>
    public (string Text, bool Waits) End(bool folded) => Waiting == 0 && folded && Under is { Label.Length: > 0 } under ? (under.Label, true) : (Time, Waiting > 0);
    /// <summary>The folder it works in; empty for one with none.</summary>
    public string Folder { get; } = j["workdir"].Str;
    /// <summary>Why it cannot be deleted now, as the server says; null when it can.</summary>
    public string? Undeletable { get; } = j["delete"]["ok"].Bool == false ? j["delete"]["why"].Str : null;
    /// <summary>How many files a chat's copy of the repository holds that its branch does not, and the row's hint with it in words; null with nothing.</summary>
    public (int Files, string Hint)? InCopy { get; } = j["inCopy"] is { IsNull: false } copy ? (copy["files"].Int ?? 0, copy["hint"].Str) : null;
}

/// <summary>The work a chat handed out, listed under it and not by itself in the project.</summary>
/// <param name="Waiting">How many of them wait on the person.</param>
/// <param name="Label">What they wait for, in a word; empty when none does.</param>
/// <param name="More">How many are not listed.</param>
public sealed record UnderRecord(int Waiting, string Label, Many<RecordRow> Records, int More);

/// <summary>Everything the sidebar shows (`GET /api/sidebar`).</summary>
public sealed class SidebarView(Json j) : Served(j)
{
    public static readonly SidebarView Empty = new(Json.Null);

    /// <summary>The same with the projects as <paramref name="ids"/> has them; those it does not name, which came since, on top.</summary>
    public SidebarView Ordered(IReadOnlyList<string> ids)
    {
        if (Projects.Count == 0) return this;
        var at = ids.Index().ToDictionary(i => i.Item, i => i.Index);
        return new(Json.With("projects", Json.List(Projects.OrderBy(p => at.GetValueOrDefault(p.Id, -1)).Select(p => p.Json))));
    }

    public IReadOnlyList<string> ProjectIds => [.. Projects.Select(p => p.Id)];

    /// <summary>A project's Loops as one row.</summary>
    public sealed record LoopsLine(int Count, int Waiting, string Line);

    /// <summary>A project with what was last done in it, or the records in one state.</summary>
    public sealed class Group(Json j) : Served(j)
    {
        public string Id { get; } = j["id"].String ?? j["key"].Str;
        public string Name { get; } = j["name"].String ?? j["label"].Str;
        public int Waiting { get; } = j["waiting"].Int ?? 0;
        public int Working { get; } = j["working"].Int ?? 0;
        public LoopsLine? Loops { get; } = j["loops"] is { IsNull: false } l ? new(l["count"].Int ?? 0, l["waiting"].Int ?? 0, l["line"].Str) : null;
        public Many<RecordRow> Records { get; } = Rows(j["records"]);
        /// <summary>How many are not listed.</summary>
        public int More { get; } = j["more"].Int ?? 0;
    }

    /// <summary>A repository being cloned for a new project, or one that did not come.</summary>
    public sealed class Clone(Json j) : Served(j)
    {
        public string Id { get; } = j["id"].Str;
        public string Name { get; } = j["name"].Str;
        public bool Failed { get; } = j["state"].Str == "failed";
        /// <summary>How far it is, in the server's words.</summary>
        public string Line { get; } = j["line"].Str;
        /// <summary>Why it did not come.</summary>
        public string? Why { get; } = j["why"].String;
    }

    public Many<Clone> Cloning { get; } = [.. j["cloning"].Array.Select(c => new Clone(c))];
    public Many<Group> Projects { get; } = Groups(j["projects"]);
    public Many<RecordRow> Loose { get; } = Rows(j["loose"]);
    public int LooseMore { get; } = j["looseMore"].Int ?? 0;
    public Many<Group> ByState { get; } = Groups(j["byState"]);
    /// <summary>The steps to the first result; null once they are done or closed.</summary>
    public GetStarted? GetStarted { get; } = j["getStarted"] is { IsNull: false } g ? new(g) : null;

    /// <summary>Every row it lists, wherever.</summary>
    public IEnumerable<RecordRow> All => Projects.SelectMany(p => p.Records).Concat(Loose).SelectMany(r => (r.Under?.Records ?? []).Prepend(r));
    /// <summary>What is at work or in the queue, in every project.</summary>
    public Many<RecordRow> AtWork => ByState.FirstOrDefault(g => g.Id == "working")?.Records ?? [];

    private static Many<RecordRow> Rows(Json j) => [.. j.Array.Select(r => new RecordRow(r))];
    private static Many<Group> Groups(Json j) => [.. j.Array.Select(g => new Group(g))];
}
