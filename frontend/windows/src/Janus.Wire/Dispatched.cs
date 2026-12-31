using Janus.Base;

namespace Janus.Wire;

/// <summary>A record other than the one that shows it: where it opens, and where what is done to it goes.</summary>
public interface IElsewhere
{
    string Id { get; }
    Owner Owner { get; }
}

/// <summary>A piece of work a chat handed out, a record of its own, as the chat shows it.</summary>
public sealed class Dispatched(Json j) : Served(j), IElsewhere
{
    public string Id { get; } = j["id"].Str;
    public Owner Owner { get; } = Owners.Of(j["owner"].Str);
    public string Title { get; } = j["title"].Str;
    /// <summary>Who does it, the lead first.</summary>
    public Many<Person> People { get; } = [.. j["people"].Array.Select(Person.Of)];
    /// <summary>Who that is in a word: the one who does it, or the team by its name.</summary>
    public string Who { get; } = j["who"].String ?? j["people"][0]["name"].Str;
    /// <summary>That and how it went to them, where the card says it: 「派给 Codex」.</summary>
    public string To { get; } = j["to"].Str;
    /// <summary>Where it works: in the folder itself, or in a copy.</summary>
    public string Place { get; } = j["place"].Str;
    public Pill State { get; } = Pill.Of(j["state"]);
    /// <summary>What it is at, or what it waits for.</summary>
    public string Detail { get; } = j["detail"].Str;
    /// <summary>It waits on the person.</summary>
    public bool Waiting { get; } = j["waiting"].Truthy;
    public bool CanStop { get; } = j["canStop"].Truthy;
    /// <summary>Who handed it out and hears that it stopped, where that is not whose page it is on.</summary>
    public string? Told { get; } = j["told"].String;
    /// <summary>All there is to say under its title.</summary>
    public string About => string.Join(" · ", new[] { To, Place, Detail }.Where(s => s.Length > 0));
}

/// <summary>What a chat handed out: in a line, and each of it, what waits on the person first.</summary>
/// <param name="Line">How much of it goes on; empty when nothing does.</param>
/// <param name="WaitingLine">How much of it waits on the person; empty when nothing does.</param>
public sealed record DispatchedWork(string Line, string WaitingLine, int Waiting, Many<Dispatched> Items)
{
    public static readonly DispatchedWork None = new("", "", 0, []);

    public static DispatchedWork Of(Json j) => new(j["line"].Str, j["waitingLine"].Str, j["waiting"].Int ?? 0, [.. j["items"].Array.Select(i => new Dispatched(i))]);

    /// <summary>Both in one; empty once all of it is done.</summary>
    public string Lines => string.Join(L.Text("，"), new[] { Line, WaitingLine }.Where(s => s.Length > 0));

    public Dispatched? Item(string id) => Items.FirstOrDefault(i => i.Id == id);
}

/// <summary>The chat or the Loop that handed out the record whose page this is.</summary>
public sealed class DispatchedFrom(Json j) : Served(j), IElsewhere
{
    public string Id { get; } = j["id"].Str;
    /// <summary>A chat, unless the service says others joined it since.</summary>
    public Owner Owner { get; } = j["owner"].String is { } owner ? Owners.Of(owner) : Owner.Solo;
    public string Title { get; } = j["title"].Str;
}

/// <summary>Who said what the person did not: the digital employee of the chat that handed the work out, a Loop or the steward.</summary>
/// <param name="Line">That they did, and to whom.</param>
/// <param name="Words">The person's own words, when the steward passed them on; empty otherwise.</param>
/// <param name="Back">It is the chat the page leads back to.</param>
public sealed record HandedBy(string Line, Many<Person> People, string Words, bool Back)
{
    public static HandedBy? Of(Json j) => j["line"].Str is { Length: > 0 } line ? new(line, [.. j["people"].Array.Select(Person.Of)], j["words"].Str, j["back"].Truthy) : null;
}

/// <summary>The piece of work a request shown in the chat that handed it out comes from.</summary>
public sealed class AskOrigin(Json j) : Served(j), IElsewhere
{
    public string Id { get; } = j["id"].Str;
    public Owner Owner { get; } = Owners.Of(j["owner"].Str);
    public string Title { get; } = j["title"].Str;
    /// <summary>Who asks. Their id is one of that record's, which this one does not know.</summary>
    public Person By { get; } = Person.Of(j["by"]);
    /// <summary>The folder it works in.</summary>
    public string Folder { get; } = j["folder"].Str;
}
