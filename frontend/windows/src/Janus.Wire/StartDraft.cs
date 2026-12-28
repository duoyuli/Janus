using Janus.Base;

namespace Janus.Wire;

/// <summary>What the server says of something about to start (`POST /api/start/draft`).</summary>
public sealed class StartDraft(Json j) : Served(j)
{
    public sealed record Spot(string Folder, string? Branch, string Line);
    public sealed record Changes(string Line, Many<string> Files, bool CanCarry);

    /// <summary>Where it is worked on; null for a loose chat.</summary>
    public Spot? Place { get; } = j["place"] is { IsNull: false } p ? new(p["folder"].Str, p["branch"].String, p["line"].Str) : null;
    /// <summary>What was not committed there.</summary>
    public Changes? Uncommitted { get; } = j["uncommitted"] is { IsNull: false } u ? new(u["line"].Str, [.. u["files"].Strings], u["canCarry"].Truthy) : null;
    public Many<Control> Controls { get; } = [.. j["controls"].Array.Select(Control.Of)];
    public Many<string> Warnings { get; } = [.. j["warnings"].Strings];
    /// <summary>What keeps it from starting.</summary>
    public Many<Fix> Problems { get; } = [.. j["problems"].Array.Select(Fix.Of)];
    /// <summary>Who stands in for an Agent out of quota, by Agent.</summary>
    public Json Swap { get; } = j["swap"];
}

/// <summary>What the server finds at a path (`GET /api/projects/inspect`).</summary>
public sealed record FolderFacts(bool Exists, string Text)
{
    public static FolderFacts Of(Json j) => new(j["exists"].Bool != false, j["text"].Str);
}
