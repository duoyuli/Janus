using Janus.Base;

namespace Janus.Wire;

/// <summary>What a row of the list is: the brief of each day, another the person asked for, or one the steward proposed (`briefRows[].kind`).</summary>
public enum BriefKind { Daily, Proposal, Routine }

/// <summary>One of what the steward writes from time to time, as the list has it (`briefRows`).</summary>
/// <param name="N">The number it goes by; null for the brief of each day.</param>
/// <param name="When">When it is written.</param>
/// <param name="Line">What is under its name: that, and that it is paused, waits, or did not come off.</param>
/// <param name="On">It is written when its time comes.</param>
/// <param name="Fresh">The newest was not looked at yet.</param>
/// <param name="Failed">The last time did not come off.</param>
/// <param name="CanWrite">One can be asked for now.</param>
/// <param name="Note">What is said of the last time or the first one to come, where there is more to say than what was written.</param>
public sealed record BriefRow(BriefKind Kind, int? N, string Name, string When, string Line, bool On, bool Fresh, bool Failed, bool CanWrite, BriefNote? Note)
{
    public static BriefRow Of(Json j) => new(j["kind"].Named(BriefKind.Routine), j["n"].Int, j["name"].Str, j["when"].Str, j["line"].Str, j["on"].Truthy, j["fresh"].Truthy, j["failed"].Truthy, j["canWrite"].Truthy, BriefNote.Of(j["note"]));
}

/// <param name="Busy">It is being written, or in line to be.</param>
public sealed record BriefNote(string Text, bool Ok, bool Busy)
{
    public static BriefNote? Of(Json j) => j["text"].String is { } text ? new(text, j["ok"].Truthy, j["busy"].Truthy) : null;
}

/// <summary>A brief, or a draft of another, in the list of them, the newest first.</summary>
public sealed record BriefDay(string Id, string Day, string Weekday)
{
    public static BriefDay Of(Json j) => new(j["id"].Str, j["day"].Str, j["weekday"].Str);
}

/// <summary>The brief the page shows: what it says, what Janus lists under it for the person to act on, and what came of it since.</summary>
public sealed class StewardBrief(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Title { get; } = j["title"].Str;
    /// <summary>When it was written, what came in for it and where else it went; <see cref="Detail"/> has what came in from where.</summary>
    public string Meta { get; } = j["meta"].Str;
    public string Detail { get; } = j["metaDetail"].Str;
    public string Text { get; } = j["text"].Str;
    /// <summary>What writing it did besides; null for nothing.</summary>
    public string? Result { get; } = j["result"].String;
    /// <summary>What happened from it until the next one.</summary>
    public Many<string> After { get; } = [.. j["after"].Strings];
    /// <summary>The follow-ups that can be passed on, under the latest one only.</summary>
    public Many<FollowUp> Send { get; } = [.. j["send"].Array.Select(f => new FollowUp(f))];
    /// <summary>What it suggests on what the person wrote, under the latest one only.</summary>
    public Many<WikiSuggestion> Review { get; } = [.. j["review"].Array.Select(WikiSuggestion.Of)];
    /// <summary>What changed in the wiki in its time, and that in a line; null for no change.</summary>
    public string? Changed { get; } = j["changesLine"].String;
    public Many<WikiChange> Changes { get; } = [.. j["changes"].Array.Select(WikiChange.Of)];
}

/// <summary>When the brief is written each day, and where else it goes.</summary>
/// <param name="At">`HH:MM`, kept while it is off.</param>
public sealed record BriefTimes(string At, Many<BriefTo> To)
{
    public static BriefTimes Of(Json setup) => new(setup["briefAt"].Str, [.. setup["briefTo"].Array.Select(BriefTo.Of)]);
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
