using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The global inbox: what every record waits on the person for, and what they put off or ignored.</summary>
public sealed class InboxModel : Observable
{
    private readonly AppStore root;

    public InboxModel(AppStore root)
    {
        this.root = root;
        root.Changed += what =>
        {
            if (what is nameof(AppStore.InFront) or nameof(AppStore.Screen) or nameof(AppStore.ShowingSettings) && root.BeforeThePerson is { } id) root.Services.Notifier.LookedAt(id);
        };
    }

    private CancellationTokenSource? waking;

    public InboxView View { get; private set => Set(ref field, value); } = InboxView.Empty;

    /// <summary>Whether it was read once: before that, an empty inbox is not known to be empty.</summary>
    public bool Loaded { get; private set => Set(ref field, value); }

    /// <summary>Read it again: on news of any record, a mark from another client, and when the next entry put off comes back.</summary>
    public Task Refresh() => root.Read("inbox", "/api/inbox", L.Text("读取收件箱失败"), j =>
    {
        View = new(j);
        Loaded = true;
        Wake(View.NextWake);
        root.Services.Notifier.Update(View.Alerts, root.BeforeThePerson);
    });

    /// <summary>Read the lists again at <paramref name="at"/>, in place of whenever was set before.</summary>
    private async void Wake(double? at)
    {
        waking?.Cancel();
        waking = null;
        if (at is not { } ms) return;
        var mine = waking = new();
        try
        {
            // Longer than a timer takes is read again in between, which sets this anew.
            await Task.Delay(TimeSpan.FromMilliseconds(Math.Clamp(ms - Format.NowMs() + 500, 0, TimeSpan.FromDays(20).TotalMilliseconds)), mine.Token);
            await root.LoadSidebar();
        }
        catch (OperationCanceledException)
        {
            // Another time was set, or the server is gone.
        }
    }

    public void Close() => waking?.Cancel();

    /// <summary>The entries whose answer is on its way.</summary>
    public Many<string> Answering { get; private set => Set(ref field, value); } = [];

    /// <summary>Answer <paramref name="entry"/> with <paramref name="action"/>, one of its own, as its record's page would: once, however often it is clicked.</summary>
    public async Task Act(InboxEntry entry, QuickAction action)
    {
        if (action.Disabled || Answering.Contains(entry.Key)) return;
        Answering = [.. Answering, entry.Key];
        var answer = await root.Mutate(api => api.Post($"{entry.Owner.Path(entry.Record)}/actions", action.Body.With("commandId", Guid.NewGuid().ToString())), then: Refresh);
        // Answered elsewhere meanwhile (by the steward): the server says so.
        if (answer?["note"].String is { } note) root.Show(note);
        Answering = [.. Answering.Where(k => k != entry.Key)];
    }

    public Task Snooze(string key, DateTimeOffset until) => Mark(key, ("snoozedUntil", until.ToUnixTimeMilliseconds()));
    /// <summary>Bring back one put off.</summary>
    public Task Wake(string key) => Mark(key);
    /// <summary>Stop showing it: nothing is answered, and its record stays as it is.</summary>
    public Task Ignore(string key) => Mark(key, ("ignored", true));

    /// <summary>The person looked at the delivery <paramref name="entry"/> tells of, on its page: it goes. One gone meanwhile (the lead at work again) is nothing to tell them.</summary>
    internal async Task See(InboxEntry entry)
    {
        try { await root.Api.Post("/api/inbox/marks", Json.Of(("key", entry.Key), ("ignored", true))); }
        catch (ApiException) { /* It stays, or is gone already. */ }
        await Refresh();
    }

    private Task Mark(string key, params (string, Json)[] what) => root.Mutate(api => api.Post("/api/inbox/marks", Json.Of([("key", key), .. what])), then: Refresh);
}
