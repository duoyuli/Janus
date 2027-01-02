using Janus.Base;

namespace Janus.Wire;

/// <summary>What the server says of something about to start (`POST /api/start/draft`).</summary>
public sealed class StartDraft(Json j) : Served(j)
{
    public sealed record Spot(string Folder, string? Branch, bool Copy, string Line);
    public sealed record Changes(string Line, Many<string> Files, bool CanCarry);
    /// <summary>An Agent out of quota when it was last used that some of those about to start are on. <paramref name="Instead"/> can take over for this once; null when none can.</summary>
    /// <param name="Line">What happens when they stay on it.</param>
    /// <param name="SwappedLine">What happens when the other takes over.</param>
    public sealed record OutOfQuota(string Agent, string Name, string? Instead, string InsteadName, string Line, string SwappedLine);

    /// <summary>Where it is worked on; null for a temporary chat.</summary>
    public Spot? Place { get; } = j["place"] is { IsNull: false } p ? new(p["folder"].Str, p["branch"].String, p["copy"].Truthy, p["line"].Str) : null;
    /// <summary>Others can be picked to do it together with who does it.</summary>
    public bool TakesOthers { get; } = j["takesOthers"].Truthy;
    /// <summary>What was not committed there.</summary>
    public Changes? Uncommitted { get; } = j["uncommitted"] is { IsNull: false } u ? new(u["line"].Str, [.. u["files"].Strings], u["canCarry"].Truthy) : null;
    public Many<Control> Controls { get; } = [.. j["controls"].Array.Select(Control.Of)];
    public Many<string> Warnings { get; } = [.. j["warnings"].Strings];
    public Many<OutOfQuota> Quota { get; } = [.. j["quota"].Array.Select(q => new OutOfQuota(q["agent"]["id"].Str, q["agent"]["name"].Str, q["instead"]["agent"].String, q["instead"]["name"].Str, q["line"].Str, q["swappedLine"].Str))];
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
