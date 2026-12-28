using Janus.Base;

namespace Janus.Wire;

/// <summary>A brief in the list of them, the newest first.</summary>
public sealed record BriefDay(string Id, string Day, string Weekday)
{
    public static BriefDay Of(Json j) => new(j["id"].Str, j["day"].Str, j["weekday"].Str);
}

/// <summary>The brief the page shows: what it says, what Janus lists under it for the person to act on, and what came of it since.</summary>
public sealed class StewardBrief(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Title { get; } = j["title"].Str;
    /// <summary>When it was written and what came in for it, then how it went to WeChat where it was to.</summary>
    public Many<string> Facts { get; } = [.. new[] { j["meta"].Str, j["sent"]["text"].Str }.Where(s => s.Length > 0)];
    public string Text { get; } = j["text"].Str;
    /// <summary>What writing it did besides; null for nothing.</summary>
    public string? Result { get; } = j["result"].String;
    /// <summary>What happened from it until the next one.</summary>
    public Many<string> After { get; } = [.. j["after"].Strings];
    /// <summary>The follow-ups that can be passed on, under the latest one only.</summary>
    public Many<FollowUp> Send { get; } = [.. j["send"].Array.Select(f => new FollowUp(f))];
    /// <summary>What it suggests on what the person wrote, under the latest one only.</summary>
    public Many<WikiSuggestion> Review { get; } = [.. j["review"].Array.Select(WikiSuggestion.Of)];
    /// <summary>What changed in the wiki in its time.</summary>
    public Many<WikiChange> Changes { get; } = [.. j["changes"].Array.Select(WikiChange.Of)];
}

/// <summary>When the brief is written each day, and where else it goes.</summary>
/// <param name="At">`HH:MM`; empty for no brief.</param>
/// <param name="Default">The time it takes when it is turned back on.</param>
public sealed record BriefTimes(string At, string Default, string Line, Many<BriefTo> To)
{
    public bool On => At.Length > 0;

    public static BriefTimes Of(Json setup) => new(setup["briefAt"].Str, setup["briefDefault"].Str, setup["briefLine"].Str, [.. setup["briefTo"].Array.Select(BriefTo.Of)]);
}

/// <summary>Somewhere else a brief can go.</summary>
/// <param name="Field">The setting that keeps it.</param>
/// <param name="Takes">It can be turned.</param>
public sealed record BriefTo(string Field, string Label, string Note, bool On, bool Takes)
{
    public static BriefTo Of(Json j) => new(j["field"].Str, j["label"].Str, j["note"].Str, j["on"].Truthy, j["enabled"].Truthy);
}

/// <summary>A change the steward suggests to a line the person wrote, which it never changes itself: the line as it is and as it would be, either empty where there is none.</summary>
/// <param name="Page">The page it is on, by its path in the wiki.</param>
public sealed record WikiSuggestion(string Id, string Page, string Line, string Was, string Text, string Why)
{
    /// <summary>What the page is called.</summary>
    public string Title => Page[(Page.LastIndexOf('/') + 1)..];

    public static WikiSuggestion Of(Json j) => new(j["id"].Str, j["page"].Str, j["line"].Str, j["was"].Str, j["text"].Str, j["why"].Str);
}

/// <summary>A change of the wiki: what it was, who made it and when.</summary>
/// <param name="Page">The page it changed, while that is there.</param>
public sealed record WikiChange(string Commit, string? Page, string Line, string Who, string At)
{
    public static WikiChange Of(Json j) => new(j["commit"].Str, j["page"].String, j["line"].Str, j["who"].Str, j["at"].Str);
}
