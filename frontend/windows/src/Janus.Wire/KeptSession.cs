using Janus.Base;

namespace Janus.Wire;

/// <summary>How many conversations with Agents are kept whole for the steward to look up, as the server says it, and what that means.</summary>
public sealed record KeptCount(int Count, string Line, string Note);

/// <summary>A conversation with an Agent kept whole.</summary>
public sealed record KeptSession(long N, string Title, string Detail);

/// <summary>Those that match what the person looks for; <see cref="Next"/> is how many to ask for to see more, <see cref="Empty"/> what to say when there are none.</summary>
public sealed class KeptList(Json j) : Served(j)
{
    public Many<KeptSession> Rows { get; } = [.. j["rows"].Array.Select(r => new KeptSession(r["n"].Int ?? 0, r["title"].Str, r["sub"].Str))];
    public int? Next { get; } = j["next"].Int;
    public string? Empty { get; } = j["empty"].String;
}
