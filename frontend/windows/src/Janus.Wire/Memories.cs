using Janus.Base;

namespace Janus.Wire;

/// <summary>Something kept of a project for whoever works there next, as the server words it (`GET /api/projects/{id}/memories`).</summary>
public sealed class Memory(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Title { get; } = j["title"].Str;
    /// <summary>What sort of thing it is, in a word.</summary>
    public string Kind { get; } = j["kindLabel"].Str;
}

/// <summary>A project's memory, and its consolidation.</summary>
public sealed class ProjectMemory(Json j) : Served(j)
{
    public Many<Memory> All { get; } = [.. j["memories"].Array.Select(m => new Memory(m))];
}
