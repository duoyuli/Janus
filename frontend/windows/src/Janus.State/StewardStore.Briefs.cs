using System.Globalization;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The briefs: which one shows, writing one now, and when one is written each day.</summary>
public sealed partial class StewardStore
{
    /// <summary>The brief the panel shows; null for the latest.</summary>
    public string? Brief { get; private set => Set(ref field, value); }

    /// <summary>A brief the person asked for is being written.</summary>
    public bool Briefing { get; private set => Set(ref field, value); }

    /// <summary>The time zone Janus tells the time by; empty until that is read.</summary>
    public string Zone { get; private set => Set(ref field, value); } = "";

    /// <summary>One can be asked for now: there is something to read, and the steward is at nothing.</summary>
    public bool CanBrief => !Briefing && View is { Working: null, Sources.Count: > 0 };

    /// <summary>Show brief <paramref name="id"/> in the panel.</summary>
    public Task ShowBrief(string? id)
    {
        (Brief, Tab) = (id, StewardTab.Briefs);
        return Load();
    }

    /// <summary>Have it look over what is new and write today's brief.</summary>
    public async Task WriteBrief()
    {
        if (!CanBrief) return;
        Briefing = true;
        await ShowBrief(null);
        await Change(api => api.Post("/api/steward/brief", Json.Of(), Answer), L.Text("简报没写成"));
        Briefing = false;
    }

    /// <summary>Delete a brief once the person said so; the panel goes on with the latest.</summary>
    public async Task DropBrief(StewardBrief brief)
    {
        if (!await Root.Services.Effects.Ask(new(L.Text($"删除「{brief.Title}」？"), L.Text("删了就找不回来；今天的删了，今天也不会再写一份。"), L.Text("删除")))) return;
        if (Brief == brief.Id) Brief = null;
        await Change(api => api.Delete($"/api/steward/briefs/{Api.Q(brief.Id)}"), L.Text("没删掉"));
    }

    /// <summary>Write one each day, or none; whether the server took it.</summary>
    public Task<bool> BriefDaily(bool on) => Save(("briefAt", on ? View?.Setup.Brief.Default ?? "" : ""));

    /// <summary>When it is written each day, and where else it goes (<paramref name="to"/>: the setting of each, and whether).</summary>
    public Task<bool> BriefAt(int hour, int minute, IEnumerable<KeyValuePair<string, bool>> to) =>
        Save([("briefAt", string.Create(CultureInfo.InvariantCulture, $"{hour:00}:{minute:00}")), .. to.Select(t => (t.Key, (Json)t.Value))]);

    public Task LoadZone() => Root.Read("steward time zone", "/api/time-zone", null, j => Zone = j["using"].Str);

    /// <summary>Take a suggestion on what the person wrote, or let it go.</summary>
    public Task Answered(WikiSuggestion suggestion, bool adopt) =>
        Change(api => api.Post($"/api/steward/suggestions/{Api.Q(suggestion.Id)}/{(adopt ? "adopt" : "dismiss")}", Json.Of()), L.Text("没存上"));
}
