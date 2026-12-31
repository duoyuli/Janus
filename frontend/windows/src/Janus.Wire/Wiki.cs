using Janus.Base;

namespace Janus.Wire;

/// <summary>The steward's wiki as its tab lists it (`wiki` of `GET /api/steward`, `backend/crates/janus-steward/src/wiki/mod.rs`): the person's own page, the others by kind, and how the looks over what came in go.</summary>
public sealed class WikiView(Json j) : Served(j)
{
    public sealed record Kind(string Id, string Label);

    public WikiRow? Me { get; } = j["me"].IsNull ? null : WikiRow.Of(j["me"]);
    public Many<WikiGroup> Groups { get; } = [.. j["groups"].Array.Select(g => new WikiGroup(g))];
    /// <summary>What is said while there is no page.</summary>
    public string? Empty { get; } = j["empty"].String;
    /// <summary>What the steward suggests on what the person wrote.</summary>
    public Many<WikiSuggestion> Suggestions { get; } = [.. j["suggestions"].Array.Select(WikiSuggestion.Of)];
    /// <summary>What a new page can be about.</summary>
    public Many<Kind> Kinds { get; } = [.. j["kinds"].Array.Select(k => new Kind(k["kind"].Str, k["label"].Str))];
    /// <summary>When it was looked over and will be next; empty until the steward is set up.</summary>
    public string Line { get; } = j["status"]["line"].Str;
    /// <summary>What the button that has it looked over now says, and that it has to wait; null while it cannot be.</summary>
    public (string Label, bool Busy)? Organize { get; } = j["status"]["action"].String is { } action ? (action, j["status"]["busy"].Truthy) : null;
    /// <summary>How it is kept in sync with the person's Git repository; null while there is no wiki to say it of.</summary>
    public WikiRemote? Remote { get; } = j["remote"].IsNull ? null : new(j["remote"]);
    /// <summary>Why the last look did not get done.</summary>
    public Problem? Failure { get; } = Problem.Of(j["status"]["failure"]);

    /// <summary>Whether <paramref name="row"/> is one the person looks for.</summary>
    public static bool Matches(WikiRow row, string query) => query.Trim() is var q && (q.Length == 0 || row.Title.Contains(q, StringComparison.CurrentCultureIgnoreCase));
}

/// <summary>The wiki and the person's own Git repository (`wiki.remote`): not connected and how to be, or how the sync goes.</summary>
public sealed class WikiRemote(Json j) : Served(j)
{
    /// <summary>What only the person can decide, and what they can answer.</summary>
    public sealed record Question(string Line, Many<Answer> Choices);
    public sealed record Answer(string Choice, string Label);

    public bool Connected { get; } = j["connected"].Truthy;
    public string Line { get; } = j["line"].Str;
    /// <summary>When it last pushed and fetched, or what holds it up.</summary>
    public string Detail { get; } = j["detail"].Str;
    public Problem? Problem { get; } = Problem.Of(j["problem"]);
    /// <summary>Nothing syncs until it is answered.</summary>
    public Question? Ask { get; } = j["ask"].IsNull ? null : new(j["ask"]["line"].Str, [.. j["ask"]["choices"].Array.Select(c => new Answer(c["choice"].Str, c["label"].Str))]);
    /// <summary>The pages both sides of which were kept, for the person to put in order.</summary>
    public Many<string> Tidy { get; } = [.. j["tidy"].Strings];

    // What the buttons, the field and the lines about them say.
    public string Connect { get; } = j["action"].Str;
    public string Note { get; } = j["note"].Str;
    public string Hint { get; } = j["placeholder"].Str;
    public string Test { get; } = j["test"].Str;
    public string Sync { get; } = j["sync"].Str;
    public string Disconnect { get; } = j["disconnect"].Str;
    public string DisconnectNote { get; } = j["disconnectNote"].Str;
}

/// <summary>One line of the test of a repository's address.</summary>
public sealed record WikiCheck(string Line, string Detail, Tone Tone)
{
    public static WikiCheck Of(Json j) => new(j["line"].Str, j["detail"].Str, j["tone"].Named(Tone.Gray));
}

/// <summary>A page in the list.</summary>
/// <param name="Name">Its path in the wiki, without `.md`.</param>
/// <param name="Unseen">The steward changed it since the person last opened it.</param>
/// <param name="Private">The steward neither reads nor changes it.</param>
public sealed record WikiRow(string Name, string Title, bool Unseen, bool Private)
{
    public static WikiRow Of(Json j) => new(j["name"].Str, j["title"].Str, j["unseen"].Truthy, j["private"].Truthy);
}

/// <summary>The pages of one kind: the first few, and the rest at a click.</summary>
public sealed class WikiGroup(Json j) : Served(j)
{
    private readonly Many<WikiRow> top = [.. j["top"].Array.Select(WikiRow.Of)], rest = [.. j["rest"].Array.Select(WikiRow.Of)];

    public string Kind { get; } = j["kind"].Str;
    public string Label { get; } = j["label"].Str;
    public int Count { get; } = j["count"].Int ?? 0;
    /// <summary>How many of them, listed or not, the steward changed since the person last opened them, in a word; null for none.</summary>
    public string? Fresh { get; } = j["fresh"].String;

    /// <summary>The ones listed: none once <paramref name="folded"/>, all of them once <paramref name="whole"/>, and those found wherever they are while something is looked for. The page that is
    /// <paramref name="open"/> always is.</summary>
    public Many<WikiRow> Listed(string query, bool folded = false, bool whole = false, string? open = null)
    {
        if (query.Trim().Length > 0) return [.. top.Concat(rest).Where(r => WikiView.Matches(r, query))];
        if (folded) return [.. top.Concat(rest).Where(r => r.Name == open)];
        return [.. top, .. whole ? rest : rest.Where(r => r.Name == open)];
    }

    /// <summary>How many the list does not show until the rest is asked for: the page that is <paramref name="open"/> is there already.</summary>
    public int Left(string? open) => rest.Count(r => r.Name != open);
}

/// <summary>A page that is named somewhere, to open.</summary>
public sealed record WikiLink(string Page, string Title);

/// <summary>Words of a page; those that name another one open it.</summary>
public sealed record WikiPart(string Text, string? Page)
{
    public static Many<WikiPart> Of(Json parts) => [.. parts.Array.Select(p => new WikiPart(p["text"].Str, p["page"].String))];
}

/// <summary>What an item rests on: the words, where they came from and when. It goes by its number through the page.</summary>
public sealed record WikiRef(int N, string Title, string Quote, string From)
{
    public static WikiRef Of(Json j) => new(j["n"].Int ?? 0, j["title"].Str, j["quote"].Str, string.Join(" · ", new[] { j["source"].Str, j["at"].Str }.Where(s => s.Length > 0)));
}

/// <param name="Mine">The person wrote it: the steward does not change it, only suggests.</param>
public sealed record WikiItem(string Id, Many<WikiPart> Words, bool Mine, Many<WikiRef> Refs);

/// <param name="Notes">The person's own lines that are no items.</param>
public sealed record WikiSection(string Heading, Many<WikiItem> Items, Many<string> Notes)
{
    public static WikiSection Of(Json j) => new(j["heading"].Str,
        [.. j["items"].Array.Select(i => new WikiItem(i["id"].Str, WikiPart.Of(i["parts"]), i["mine"].Truthy, [.. i["refs"].Array.Select(WikiRef.Of)]))], [.. j["notes"].Strings]);
}

/// <summary>A change of a page, by its commit.</summary>
/// <param name="CanUndo">Nothing changed the page since.</param>
public sealed record WikiEdit(string Commit, string Line, string Who, string At, bool CanUndo)
{
    public static WikiEdit Of(Json j) => new(j["commit"].Str, j["line"].Str, j["who"].Str, j["at"].Str, j["canUndo"].Truthy);
}

/// <summary>One page as the server reads it (`GET /api/steward/wiki/page`).</summary>
public sealed class WikiPage(Json j) : Served(j)
{
    public sealed record Due(string Id, string Text, string At);

    public string Name { get; } = j["name"].Str;
    public string Title { get; } = j["title"].Str;
    public bool Private { get; } = j["private"].Truthy;
    /// <summary>Who changed it last, how many items it has, and its other names.</summary>
    public string Facts { get; } = string.Join(" · ", j["aliases"].Strings.Prepend(j["meta"].Str));
    /// <summary>Its file.</summary>
    public string Path { get; } = j["path"].Str;
    /// <summary>The whole of its Markdown.</summary>
    public string Text { get; } = j["text"].Str;
    /// <summary>What the person has to put in order in it; null for nothing.</summary>
    public string? Tidy { get; } = j["tidy"].String;
    public WikiItem? Summary { get; } = j["summary"].Str.Length == 0 ? null : new("", WikiPart.Of(j["summaryParts"]), j["summaryMine"].Truthy, []);
    public Many<WikiSection> Sections { get; } = [.. j["sections"].Array.Select(WikiSection.Of)];
    /// <summary>On the person's own page: what chats and tasks are told of it.</summary>
    public string? AboutYou { get; } = j["aboutYou"].String;
    public Many<WikiSuggestion> Suggestions { get; } = [.. j["suggestions"].Array.Select(WikiSuggestion.Of)];
    /// <summary>The open follow-ups about it.</summary>
    public Many<Due> FollowUps { get; } = [.. j["followUps"].Array.Select(f => new Due(f["id"].Str, f["text"].Str, f["due"].Str))];
    /// <summary>The pages that name it.</summary>
    public Many<WikiLink> Backlinks { get; } = [.. j["backlinks"].Array.Select(b => new WikiLink(b["name"].Str, b["title"].Str))];
    public Many<WikiEdit> History { get; } = [.. j["history"].Array.Select(WikiEdit.Of)];
    /// <summary>Who may change what in it.</summary>
    public string Note { get; } = j["note"].Str;
}
