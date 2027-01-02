using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Someone in a record: their face and name, and whether they lead others.</summary>
/// <param name="Duty">What they are responsible for.</param>
/// <param name="Setup">Their Agent, model, effort and permission mode, in words.</param>
/// <param name="Version">Which version of the digital employee they were made from.</param>
public sealed record Speaker(Person Person, bool Leads, string Duty = "", string Setup = "", string Version = "")
{
    /// <summary>What there is to say of them beside their name, a line each.</summary>
    public IReadOnlyList<string> More => [.. new[] { Duty, Setup, Version }.Where(line => line.Length > 0)];
}

/// <summary>The open task or chat, as what the person reviews and answers in it needs to know it.</summary>
public interface IRecord
{
    AppStore Root { get; }
    /// <summary>`/api/runs/{id}` or `/api/solos/{id}`.</summary>
    string Path { get; }
    /// <summary>Its folder: what is in it is shown by its path from there.</summary>
    string Folder { get; }
    Speaker Who(string member);
    /// <summary>The project it works in, by the name it had then where that one is gone; null for a temporary chat.</summary>
    (string Id, string Name)? Project { get; }
    /// <summary>Those on it as a team, to keep or to change; null where that is not known.</summary>
    Crew? CrewNow { get; }
    /// <summary>Send an action (`POST {Path}/actions`), once and at the position shown; whether it was done. One that was not, or came to something settled elsewhere, is told to the person there.</summary>
    Task<bool> Act(Json body);
    /// <summary>Send an action to another record, <paramref name="to"/>, as things stand there; the same otherwise.</summary>
    Task<bool> ActOn(IElsewhere to, Json body) => Root.ActOn(to, body);
    /// <summary>Open another record from here.</summary>
    void Open(IElsewhere other) => Root.Open(new Screen.Record(other.Id, other.Owner));
    /// <summary>Open <paramref name="session"/>, to write in it.</summary>
    void OpenSession(SessionTarget session);
    /// <summary>Opens the audit log at an event; null for a chat, which shows none.</summary>
    Action<int>? Audited { get; }
}
