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
public sealed class DispatchedFrom(Json j) : Served(j)
{
    /// <summary>Where it is read; null once it is deleted.</summary>
    public Record? Of { get; } = j["id"].String is { } id ? new(id, Owners.Of(j["owner"].Str), j["title"].Str) : null;
    /// <summary>Who told the one who does it what to do; null where the service does not say.</summary>
    public HandedBy? By { get; } = HandedBy.Of(j);

    /// <param name="Owner">A chat, unless others joined it since.</param>
    public sealed record Record(string Id, Owner Owner, string Title) : IElsewhere;
}

/// <summary>Who said what the person did not: the digital employee of the chat that handed the work out.</summary>
/// <param name="Line">That they did, and to whom.</param>
public sealed record HandedBy(string Line, Many<Person> People)
{
    public static HandedBy? Of(Json j) => j["line"].Str is { Length: > 0 } line ? new(line, [.. j["people"].Array.Select(Person.Of)]) : null;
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
