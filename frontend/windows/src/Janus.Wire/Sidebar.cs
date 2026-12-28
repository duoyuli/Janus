using Janus.Base;

namespace Janus.Wire;

/// <summary>The words and the tone of a state, as the server says it (`Pill`).</summary>
public sealed record Pill(string Text, Tone Tone)
{
    public static Pill Of(Json j) => new(j["text"].Str, j["tone"].Named(Tone.Gray));
}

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
    /// <summary>Its project's name; null for a loose chat.</summary>
    public string? ProjectName { get; } = j["projectName"].String;
}

/// <summary>Everything the sidebar shows (`GET /api/sidebar`).</summary>
public sealed class SidebarView(Json j) : Served(j)
{
    public static readonly SidebarView Empty = new(Json.Null);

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

    private static Many<RecordRow> Rows(Json j) => [.. j.Array.Select(r => new RecordRow(r))];
    private static Many<Group> Groups(Json j) => [.. j.Array.Select(g => new Group(g))];
}
