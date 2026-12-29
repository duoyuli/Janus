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
    public Pill State { get; } = Pill.Of(j["state"]);
    /// <summary>What it is at, or what it waits for.</summary>
    public string Detail { get; } = j["detail"].Str;
    /// <summary>It waits on the person.</summary>
    public bool Waiting { get; } = j["waiting"].Truthy;
    public bool CanStop { get; } = j["canStop"].Truthy;
}

/// <summary>What a chat handed out: in a line, and each of it, what waits on the person first.</summary>
/// <param name="Line">How much of it goes on; empty when nothing does.</param>
/// <param name="WaitingLine">How much of it waits on the person; empty when nothing does.</param>
public sealed record DispatchedWork(string Line, string WaitingLine, int Waiting, Many<Dispatched> Items)
{
    public static readonly DispatchedWork None = new("", "", 0, []);

    public static DispatchedWork Of(Json j) => new(j["line"].Str, j["waitingLine"].Str, j["waiting"].Int ?? 0, [.. j["items"].Array.Select(i => new Dispatched(i))]);

    /// <summary>Both in one; empty once all of it is done.</summary>
    public string Lines => string.Join(" · ", new[] { Line, WaitingLine }.Where(s => s.Length > 0));

    public Dispatched? Item(string id) => Items.FirstOrDefault(i => i.Id == id);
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
