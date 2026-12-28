using Janus.Base;

namespace Janus.Wire;

/// <summary>Where the steward reads (`SourceKind` in `backend/crates/janus-steward/src/sources/mod.rs`): a folder, what was said to Agents, a connected account or server. What only macOS has is <see cref="Other"/>.</summary>
public enum SourceKind { Other, Folder, Sessions, Connector }

/// <summary>A part of the sources page: what is in it, how often it is looked at, and what can be added to it.</summary>
public sealed class StewardSourcePart(Json j) : Served(j)
{
    public string Title { get; } = j["title"].Str;
    public string How { get; } = j["how"].Str;
    /// <summary>The sources in it, by id.</summary>
    public Many<string> Sources { get; } = [.. j["sources"].Strings];
    public Many<StewardAddable> Items { get; } = [.. j["items"].Array.Select(i => new StewardAddable(i)).Where(i => i.Kind != SourceKind.Other)];
}

public sealed class StewardAddable(Json j) : Served(j)
{
    public SourceKind Kind { get; } = j["kind"].Named(SourceKind.Other);
    /// <summary>Which account it connects.</summary>
    public string Preset { get; } = j["preset"].Str;
    public string Name { get; } = j["name"].Str;
    public string Detail { get; } = j["sub"].Str;
    /// <summary>There is one, and one is all there can be.</summary>
    public bool Added { get; } = j["added"].Truthy;
    /// <summary>The source there is, which this adds to.</summary>
    public string? Source { get; } = j["source"].String;
}

public sealed class StewardSource(Json j) : Served(j)
{
    /// <summary>A folder of an Agent's records; <paramref name="Of"/> is handed back as it is.</summary>
    public sealed record Records(Json Of, string Path, string Agent)
    {
        public Json Json => Json.Of(("of", Of), ("path", Path));
    }

    /// <summary>Conversations of Janus's own, read or left out.</summary>
    public sealed record Own(Json Of, string Label, string Reads, bool On);

    public string Id { get; } = j["id"].Str;
    public SourceKind Kind { get; } = j["kind"].Named(SourceKind.Other);
    public string Name { get; } = j["name"].Str;
    public bool Enabled { get; } = j["enabled"].Truthy;
    /// <summary>What came in from it, or why it cannot be read.</summary>
    public string Line { get; } = j["line"].Str;
    public string Path { get; } = j["path"].Str;
    public Many<Records> Folders { get; } = [.. j["records"].Array.Select(r => new Records(r["of"], r["path"].Str, r["agent"].Str))];
    public Many<Own> Janus { get; } = [.. j["janus"].Array.Select(r => new Own(r["of"], r["label"].Str, r["reads"].Str, r["on"].Truthy))];
    /// <summary>What is kept of whole conversations with Agents; null for a source that keeps none.</summary>
    public KeptCount? Kept { get; } = j["sessions"].IsNull ? null : new(j["sessions"]["count"].Int ?? 0, j["sessions"]["line"].Str, j["sessions"]["note"].Str);
    public StewardAccount? Account { get; } = j["connector"].IsNull ? null : new(j["connector"]);
    public Pace? Tidy { get; } = Pace.Of(j["tidy"]);
    /// <summary>Of tidying: how it stands, and that a look at it has to wait.</summary>
    public (string Line, bool Busy) Tidying { get; } = (j["tidy"]["line"].Str, j["tidy"]["busy"].Truthy);
    public Problem? Problem { get; } = Problem.Of(j["connector"]["status"]["problem"]) ?? Problem.Of(j["problem"]);
}

/// <summary>How often something is done to a source, among the choices there are.</summary>
public sealed record Pace(string Every, Many<(string Id, string Label)> Choices, string Label, string Note)
{
    public const string Never = "off";
    public string Shown => Choices.FirstOrDefault(c => c.Id == Every).Label ?? Every;
    public static Pace? Of(Json j) => j["every"].String is not { } every ? null : new(every, [.. j["choices"].Array.Select(c => (c["every"].Str, c["label"].Str))], j["label"].Str, j["note"].Str);
}

/// <summary>What the person wants collected from an account, in their words.</summary>
public sealed record AccountWant(string Text, string Default, string Note)
{
    public static AccountWant? Of(Json j) => j.IsNull ? null : new(j["text"].Str, j["default"].Str, j["note"].Str);
}

/// <summary>How a connected account stands (`connectors/view.rs`); one this app does not know is as any other that works.</summary>
public enum AccountState { Ok, Off, Login, Limited, Down, NewTools, Lookup, First }

/// <summary>A connected account or server, on its source's card.</summary>
public sealed class StewardAccount(Json j) : Served(j)
{
    /// <summary>A server of the person's own is looked into while answering, or collected from too.</summary>
    public sealed record Uses(bool Collect, string Label, string Line);
    public sealed record Left(string Key, string Title, string Line, string Collect);
    public sealed record Item(string Title, string Detail, Uri? Link);

    public string Preset { get; } = j["preset"].Str;
    public AccountState State { get; } = j["status"]["kind"].Named(AccountState.Ok);
    /// <summary>It asks for the person.</summary>
    public bool Alert { get; } = j["status"]["alert"].Truthy;
    public Uses? Use { get; } = j["use"].IsNull ? null : new(j["use"]["collect"].Truthy, j["use"]["label"].Str, j["use"]["line"].Str);
    public AccountWant? Want { get; } = AccountWant.Of(j["want"]);
    public Pace? Every { get; } = Pace.Of(j["every"]);
    /// <summary>What came in today and what was left; null while nothing is collected.</summary>
    public (string Line, Many<Left> Left, string Note)? Today { get; } = j["today"].IsNull ? null : (j["today"]["line"].Str,
        [.. j["today"]["skipped"].Array.Select(k => new Left(k["key"].Str, k["title"].Str, string.Join(" · ", new[] { k["reason"].Str, k["when"].Str }.Where(s => s.Length > 0)), k["collectKind"].Str))],
        j["today"]["skippedNote"].Str);
    public Many<Item> Recent { get; } = [.. j["recent"].Array.Select(r => new Item(r["title"].Str, r["meta"].Str, r["link"].WebPage()))];
    public string Collects { get; } = j["collects"].Str;
    public string Egress { get; } = string.Join(" → ", new[] { j["egress"].Str, j["model"].Str }.Where(s => s.Length > 0));
    /// <summary>What it is looked into with while answering, and that there is more it may not use.</summary>
    public Many<string> Tools { get; } = [.. j["tools"]["on"].Strings.Append(j["tools"]["offLine"].Str).Where(s => s.Length > 0)];
    /// <summary>Who is signed in, and since when.</summary>
    public string Signed { get; } = j["signed"].Str;
    public bool SignsOut { get; } = j["signedIn"].Truthy && j["canSignOut"].Truthy;
    public string SignInAgain { get; } = j["signInAgain"].Str;
    /// <summary>Where the service itself takes the permission back.</summary>
    public string Revoke { get; } = j["revoke"].Str;
}

/// <summary>A step of connecting an account (`Step` in `connectors/view.rs`).</summary>
public enum ConnectStep { About, Password, Login, Want, Preview, Address, Check, Tools, Use }

/// <summary>An account that can be connected, with what its sheet says and goes through.</summary>
public sealed class StewardPreset(Json j) : Served(j)
{
    /// <summary>The one that is a server of the person's own.</summary>
    public const string Custom = "custom";

    public string Id { get; } = j["preset"].Str;
    public string Title { get; } = j["title"].Str;
    public string Lead { get; } = j["lead"].Str;
    public Many<(string What, string Said)> Say { get; } = [.. j["say"].Array.Select(s => (s["k"].Str, s["v"].Str))];
    public Many<(ConnectStep Step, string Label)> Steps { get; } = [.. j["steps"].Array.Select(s => (s["key"].Named(ConnectStep.Use), s["label"].Str))];
}

/// <summary>How a connection under way is signed in to.</summary>
public enum ConnectLogin { None, Oauth, Token, Password }

/// <summary>A connection under way (`/api/steward/connect`), as the server last said it.</summary>
public sealed class StewardConnection(Json j) : Served(j)
{
    public sealed record Tool(string Name, string Description, bool ReadOnly, bool On);

    public string Id { get; } = j["flow"].Str;
    /// <summary>The source it changes; null for a new one.</summary>
    public string? Source { get; } = j["source"].String;
    public string? Title { get; } = j["title"].String;
    public ConnectLogin Login { get; } = j["login"].Named(ConnectLogin.None);
    public bool Signed { get; } = j["signed"].Str == "done";
    /// <summary>The browser has the sign-in's page.</summary>
    public bool Waits { get; } = j["signed"].Str == "waiting";
    public string? SignedLine { get; } = j["signedLine"].String;
    public string LoginLine { get; } = j["loginLine"].Str;
    public Many<(bool Ok, string Line)> Checks { get; } = [.. j["checks"].Array.Select(c => (c["ok"].Truthy, c["line"].Str))];
    /// <summary>That what is asked goes through someone else's server.</summary>
    public string? PassesThrough { get; } = j["passesThrough"].String;
    public Many<Tool> Tools { get; } = [.. j["tools"].Array.Select(t => new Tool(t["name"].Str, t["description"].Str, t["readOnly"].Truthy, t["on"].Truthy))];
    public string? LockedLine { get; } = j["lockedLine"].String;
    public AccountWant? Want { get; } = AccountWant.Of(j["want"]);
    public bool Collects { get; } = j["uses"].Str == "collect";
    public string Name { get; } = j["name"].Str;
    public Problem? Problem { get; } = Problem.Of(j["problem"]);
}

/// <summary>What collecting would bring in.</summary>
public sealed class ConnectPreview(Json j) : Served(j)
{
    public string Line { get; } = j["line"].Str;
    public string Note { get; } = j["note"].Str;
    public Many<(string Title, string Detail)> Kept { get; } = [.. j["samples"].Array.Select(s => (s["title"].Str, s["meta"].Str))];
    public Many<(string Title, string Detail)> Skipped { get; } = [.. j["skipped"].Array.Select(s => (s["title"].Str, s["reason"].Str))];
}

/// <summary>What a change of a plan does (`TidyOp` in `backend/crates/janus-steward/src/tidy/mod.rs`).</summary>
public enum TidyChange { Move, Mkdir, Trash }

/// <summary>A plan to tidy a folder, waiting for the person's go.</summary>
public sealed class TidyPlan(Json j) : Served(j)
{
    public sealed record Change(int Index, TidyChange Kind, string Line);
    public sealed record Group(string Name, string Line, Many<Change> Changes);

    public string Id { get; } = j["id"].Str;
    public string Source { get; } = j["source"].Str;
    public string SourceId { get; } = j["sourceId"].Str;
    public string Why { get; } = j["why"].Str;
    /// <summary>What it does in sum, and when it was made.</summary>
    public string Line { get; } = $"{j["line"].Str} · {j["at"].Str}";
    public Many<Group> Groups { get; } = [.. j["groups"].Array.Select(g => new Group(g["name"].Str, g["line"].Str,
        [.. g["changes"].Array.Select(c => new Change(c["index"].Int ?? 0, c["kind"].Named(TidyChange.Move), c["line"].Str))]))];
    /// <summary>What running it never does.</summary>
    public Many<string> Keeps { get; } = [.. j["keeps"].Strings];
}

public static class WebPages
{
    /// <summary>The page an address from elsewhere names; null for anything a browser does not open.</summary>
    public static Uri? WebPage(this Json j) => Uri.TryCreate(j.String, UriKind.Absolute, out var page) && (page.Scheme == Uri.UriSchemeHttps || page.Scheme == Uri.UriSchemeHttp) ? page : null;
}
