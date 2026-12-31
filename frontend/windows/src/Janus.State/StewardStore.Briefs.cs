using System.Globalization;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the page of the briefs shows.</summary>
public abstract record BriefPage
{
    /// <summary>The brief of each day.</summary>
    public sealed record Daily : BriefPage;
    /// <summary>Another the person asked for, or the proposal of one, by its number.</summary>
    public sealed record Asked(int N) : BriefPage;
    /// <summary>How to have it write one more.</summary>
    public sealed record More : BriefPage;
}

/// <summary>The briefs: which one shows and of which day, that it was looked at, writing one now, and when the daily one is written.</summary>
public sealed partial class StewardStore
{
    /// <summary>Those the person had before them: each is told once.</summary>
    private readonly HashSet<string> seen = [];

    public BriefPage BriefPage { get; private set => Set(ref field, value); } = new BriefPage.Daily();

    /// <summary>The row of the list that shows; null while it is how to have one more, or nothing is read.</summary>
    public BriefRow? BriefShown => BriefPage is BriefPage.More ? null : View?.BriefRows.FirstOrDefault(r => r.N == (BriefPage as BriefPage.Asked)?.N);

    /// <summary>The daily brief the page shows; null for the latest.</summary>
    public string? Brief { get; private set => Set(ref field, value); }

    /// <summary>A daily brief the person asked for is being written.</summary>
    public bool Briefing { get; private set => Set(ref field, value); }

    /// <summary>The panel lies over the conversation, which is not seen under it.</summary>
    public bool Over { get; set => Set(ref field, value); }

    /// <summary>The time zone Janus tells the time by; empty until that is read.</summary>
    public string Zone { get; private set => Set(ref field, value); } = "";

    /// <summary>Show what <paramref name="row"/> of the list is, its newest.</summary>
    public Task ShowBrief(BriefRow row) => row.N is { } n ? ShowRoutine(n) : ShowBrief((string?)null);

    /// <summary>Show the daily brief <paramref name="id"/>, or the latest.</summary>
    public Task ShowBrief(string? id)
    {
        (BriefPage, Brief, Tab) = (new BriefPage.Daily(), id, StewardTab.Briefs);
        return Load();
    }

    /// <summary>The person wants one more: how to say so shows, and the box takes the keyboard. Over the conversation the panel stays for them to read, and the box waits until they go there.</summary>
    public void AskForBrief()
    {
        (BriefPage, Tab) = (new BriefPage.More(), StewardTab.Briefs);
        if (!Over) Write(Draft);
    }

    /// <summary>One that is not there any more (turned down, deleted, or taken in by the one it changed) gives way to the daily brief.</summary>
    private void KeepBrief()
    {
        if (BriefPage is BriefPage.Asked && BriefShown is null) BriefPage = new BriefPage.Daily();
    }

    /// <summary>What is new and shows is seen, once the person has it before them.</summary>
    public async Task SeeBrief()
    {
        if (!Root.InFront || Root.ShowingSettings || Root.Screen is not Screen.Steward || Tab != StewardTab.Briefs || BriefShown is not { Fresh: true } row) return;
        if ((row.N is null ? View?.Brief?.Id : Drafts.Value?.Draft?.Id) is not { } id || !seen.Add(id)) return;
        try { await Root.Api.Post($"/api/steward/briefs/{Api.Q(id)}/seen", Json.Of()); }
        catch (ApiException)
        {
            // Nothing the person did: it is told again when the page next changes.
            seen.Remove(id);
            return;
        }
        await Load();
    }

    /// <summary>Have it look over what is new and write today's brief.</summary>
    public async Task WriteBrief()
    {
        if (Briefing || View?.BriefRows.FirstOrDefault(r => r.Kind == BriefKind.Daily) is not { CanWrite: true }) return;
        Briefing = true;
        await ShowBrief((string?)null);
        await Change(api => api.Post("/api/steward/brief", Json.Of(), Answer), L.Text("简报没写成"));
        Briefing = false;
    }

    /// <summary>Delete a brief once the person said so; the page goes on with the latest.</summary>
    public async Task DropBrief(StewardBrief brief)
    {
        if (!await Root.Services.Effects.Ask(new(L.Text($"删除「{brief.Title}」？"), L.Text("删了就找不回来；今天的删了，今天也不会再写一份。"), L.Text("删除")))) return;
        if (Brief == brief.Id) Brief = null;
        await Change(api => api.Delete($"/api/steward/briefs/{Api.Q(brief.Id)}"), L.Text("没删掉"));
    }

    /// <summary>Write what <paramref name="row"/> is when its time comes, or no longer; whether the server took it.</summary>
    public Task<bool> TurnBrief(BriefRow row, bool on) => row.N is { } n ? Do(n, on ? RoutineAct.Resume : RoutineAct.Pause) : Save(("briefOn", on));

    /// <summary>When the daily one is written, and where else it goes (<paramref name="to"/>: the setting of each, and whether).</summary>
    public Task<bool> BriefAt(int hour, int minute, IEnumerable<KeyValuePair<string, bool>> to) =>
        Save([("briefAt", string.Create(CultureInfo.InvariantCulture, $"{hour:00}:{minute:00}")), .. to.Select(t => (t.Key, (Json)t.Value))]);

    public Task LoadZone() => Root.Read("steward time zone", "/api/time-zone", null, j => Zone = j["using"].Str);

    /// <summary>Take a suggestion on what the person wrote, or let it go.</summary>
    public Task Answered(WikiSuggestion suggestion, bool adopt) =>
        Change(api => api.Post($"/api/steward/suggestions/{Api.Q(suggestion.Id)}/{(adopt ? "adopt" : "dismiss")}", Json.Of()), L.Text("没存上"));
}
