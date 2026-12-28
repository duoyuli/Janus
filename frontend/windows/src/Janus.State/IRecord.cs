using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Someone in a record: their face and name, and whether they lead.</summary>
public sealed record Speaker(Person Person, bool Leads);

/// <summary>The open task or chat, as what the person reviews and answers in it needs to know it.</summary>
public interface IRecord
{
    AppStore Root { get; }
    /// <summary>`/api/runs/{id}` or `/api/solos/{id}`.</summary>
    string Path { get; }
    /// <summary>Its folder: what is in it is shown by its path from there.</summary>
    string Folder { get; }
    Speaker Who(string member);
    /// <summary>The project it works in, by the name it had then where that one is gone; null for a loose chat.</summary>
    (string Id, string Name)? Project { get; }
    /// <summary>Those on it as a team, to keep or to change; null where that is not known.</summary>
    Crew? CrewNow { get; }
    /// <summary>Send an action (`POST {Path}/actions`), once and at the position shown; whether it arrived. One that did not is told to the person there.</summary>
    Task<bool> Act(Json body);
    /// <summary>Open the conversation the server names `subtask:&lt;id&gt;` or `member:&lt;id&gt;`, to write in it.</summary>
    void OpenSession(string session);
}
